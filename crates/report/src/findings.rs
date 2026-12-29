//! What was found and what to do about it.

use std::collections::{BTreeMap, BTreeSet};

use redthread_core::{
    Amount, FixStatus, Limit, LinkKind, Measure, Measured, Node, NodeId, NodeKind, Outcome, RunId,
    SampleOf, SlaVerdict, Timestamp, name_in_title, without_number,
};

use crate::facts::Facts;
use crate::names::Names;
use crate::numbers::{amount, beside, metric};
use crate::sight::Sight;
use crate::summary::{MOST_NAMES, is_further};
use crate::words::{Words, fill};
use crate::{About, Cell, Column, Place, Section, Sentence, Table};

/// Without a full stop, because it goes into the middle of a sentence.
pub(crate) fn title_of(node: &Node) -> String {
    let title = node.content.title.trim();
    title.strip_suffix('.').unwrap_or(title).to_owned()
}

fn start_of(node: &Node) -> Option<Timestamp> {
    match &node.content.kind {
        NodeKind::Symptom { time, .. } => time.map(|it| it.window.start()),
        _ => None,
    }
}

/// The symptoms of a cause, the earliest first. Those without a time come last.
fn symptoms(sight: &Sight, chain: &BTreeSet<NodeId>) -> Vec<Node> {
    let nodes = chain.iter().filter_map(|id| sight.proven(*id));
    let symptoms = nodes.filter(|it| matches!(it.content.kind, NodeKind::Symptom { .. }));
    let mut symptoms: Vec<Node> = symptoms.cloned().collect();
    symptoms.sort_by_key(|it| (start_of(it).is_none(), start_of(it), it.added.at, it.id));
    symptoms
}

/// The run of the first symptom of a cause, and when it began.
pub(crate) fn first_symptom(sight: &Sight, cause: NodeId) -> Option<(RunId, Option<Timestamp>)> {
    let first = symptoms(sight, &sight.chain(cause)).into_iter().next()?;
    match first.content.kind {
        NodeKind::Symptom { run, .. } => Some((run, start_of(&first))),
        _ => None,
    }
}

/// The causes in the report, in the order in which their first symptoms began.
pub(crate) fn by_time(sight: &Sight) -> Vec<&Node> {
    let mut causes: Vec<&Node> = sight.causes().collect();
    causes.sort_by_cached_key(|cause| {
        let first = symptoms(sight, &sight.chain(cause.id));
        let first = first.first().and_then(start_of);
        (first.is_none(), first, cause.added.at, cause.id)
    });
    causes
}

pub(crate) fn findings(facts: &Facts, words: &Words) -> Vec<Section> {
    let causes = by_time(facts.sight);
    let found = causes.iter().map(|cause| finding(facts, cause, words));
    let mut sections: Vec<Section> = found.collect();
    sections.extend(recommendations(facts.sight, &causes, words));
    sections
}

fn finding(facts: &Facts, cause: &Node, words: &Words) -> Section {
    let sight = facts.sight;
    let chain = sight.chain(cause.id);
    let symptoms = symptoms(sight, &chain);
    let mut sentences = Vec::new();
    let mut say = |about: About, text: String, rests_on: BTreeSet<NodeId>| {
        if !text.trim().is_empty() {
            sentences.push(Sentence {
                text,
                rests_on,
                about,
            });
        }
    };
    if let Some((first, others)) = symptoms.split_first() {
        let own = BTreeSet::from([first.id]);
        say(About::card(first.id), symptom(first, words), own.clone());
        if let Some(text) = in_scenarios(facts, first, words) {
            say(About::kind("scenarios"), text, own);
        }
        let mut told = BTreeSet::from([title_of(first)]);
        let titles = others.iter().map(title_of);
        let titles: Vec<String> = titles.filter(|it| told.insert(it.clone())).collect();
        if !titles.is_empty() {
            let written = &words.report.written;
            let titles = written.list.of(&titles, usize::MAX);
            let text = fill(&written.finding.others, &[("titles", &titles)]);
            let others = others.iter().map(|it| it.id).collect();
            say(About::kind("others"), text, others);
        }
    }
    // What is closest to a symptom comes first.
    let steps = |id: NodeId| {
        let threads = sight.threads.iter().filter(|it| it.cause == id);
        threads.map(|it| it.step).min()
    };
    let between = chain.iter().filter_map(|id| sight.proven(*id));
    let between = between.filter(|it| matches!(it.content.kind, NodeKind::Hypothesis { .. }));
    let mut between: Vec<&Node> = between.collect();
    between.sort_by_key(|it| (steps(it.id), it.added.at, it.id));
    for card in between.into_iter().chain([cause]) {
        let own = BTreeSet::from([card.id]);
        say(About::card(card.id), card.content.body.clone(), own);
    }
    Section {
        place: Place::Finding { cause: cause.id },
        heading: cause.content.title.clone(),
        sentences,
        tables: Vec::new(),
    }
}

/// In which scenarios the user action that a card is called after was over its limit.
fn in_scenarios(facts: &Facts, card: &Node, words: &Words) -> Option<String> {
    let NodeKind::Symptom {
        run,
        affected,
        measured: Some(measured),
        ..
    } = &card.content.kind
    else {
        return None;
    };
    let result = &facts.runs.iter().find(|it| it.id == *run)?.result;
    let names = Names::of(result);
    // The scripts of many number the same user action for each scenario.
    let named = affected.iter().filter(|name| {
        let title = name_in_title(name);
        card.content.title.contains(&title) && names.has_action(name)
    });
    let action = without_number(named.max_by_key(|it| without_number(it).len())?);
    let is_time = matches!(measured.value, Amount::Time { .. });
    let mut scenario_of: BTreeMap<&SampleOf, &str> = BTreeMap::new();
    for scenario in &result.scenarios {
        if let Some(name) = &scenario.name {
            scenario_of.extend(scenario.rows.iter().map(|it| (&it.of, name.as_str())));
        }
    }
    let over = result.judged.iter().flat_map(|it| &it.verdicts.verdicts);
    let over = over.filter_map(|it| {
        let of = SampleOf::Element(it.element);
        let is_same = it.run.outcome == Outcome::Broken
            && matches!(it.limit, Limit::ErrorRate(_)) != is_time
            && names.is_action(&of)
            && names
                .short(&of)
                .is_some_and(|it| without_number(&it) == action);
        is_same.then_some((*scenario_of.get(&of)?, it))
    });
    let mut over: Vec<(&str, &SlaVerdict)> = over.collect();
    // The furthest over comes first.
    over.sort_by(|(_, one), (_, other)| is_further(other, one).cmp(&is_further(one, other)));
    let written = &words.report.written;
    let metric_of = |it: &SlaVerdict| metric(Measure::Limit(it.limit), &written.metrics);
    let scenarios_of = |metric: &str| {
        let same = over.iter().filter(|(_, it)| metric_of(it) == metric);
        same.map(|(scenario, _)| *scenario).collect::<BTreeSet<_>>()
    };
    let mut metrics = over.iter().map(|(_, it)| metric_of(it));
    let metric = metrics.find(|it| scenarios_of(it).len() > 1)?;
    let mut told = BTreeSet::new();
    over.retain(|(scenario, it)| metric_of(it) == metric && told.insert(*scenario));
    let scenarios = over.iter().map(|(scenario, it)| {
        let value = amount(it.run.measured, &written.amounts);
        format!("{scenario} {value}")
    });
    let scenarios: Vec<String> = scenarios.collect();
    let count = scenarios.len().to_string();
    let values = [
        ("metric", metric.as_str()),
        ("action", action),
        ("count", &count),
        ("scenarios", &written.list.of(&scenarios, MOST_NAMES)),
    ];
    Some(fill(&written.finding.scenarios, &values))
}

/// Its value and its limit, or else its text.
fn symptom(node: &Node, words: &Words) -> String {
    let written = &words.report.written;
    let NodeKind::Symptom {
        measured: Some(measured),
        ..
    } = &node.content.kind
    else {
        return node.content.body.clone();
    };
    let Measured {
        metric,
        value,
        limit,
        normal,
        ..
    } = measured;
    let title = title_of(node);
    let (line, name, other) = match (limit, normal) {
        (Some(limit), _) => (&written.finding.limit, "limit", Some(*limit)),
        (None, Some(normal)) => (&written.finding.usual, "normal", Some(*normal)),
        (None, None) => (&written.finding.measured, "", None),
    };
    let (value, other) = match other {
        Some(other) => beside(*value, other, &written.amounts),
        None => (amount(*value, &written.amounts), String::new()),
    };
    let values = [
        ("title", title.as_str()),
        ("metric", metric),
        ("value", &value),
        (name, &other),
    ];
    fill(line, &values)
}

/// Each one under the first cause that it fixes.
fn recommendations(sight: &Sight, causes: &[&Node], words: &Words) -> Vec<Section> {
    let links = sight.board.links().values();
    let fixes: Vec<_> = links
        .filter(|it| it.content.kind == LinkKind::Fixes)
        .collect();
    let mut told = BTreeSet::new();
    let mut sections = Vec::new();
    for cause in causes {
        let mut cards: Vec<&Node> = fixes
            .iter()
            .filter(|it| it.to == cause.id)
            .filter_map(|it| sight.board.nodes().get(&it.from))
            .collect();
        cards.sort_by_key(|it| (it.added.at, it.id));
        for card in cards {
            if !told.insert(card.id) {
                continue;
            }
            let fixed = causes.iter().filter(|cause| {
                let mut fixes = fixes.iter();
                fixes.any(|it| it.from == card.id && it.to == cause.id)
            });
            let fixed: Vec<&Node> = fixed.copied().collect();
            sections.extend(recommendation(card, &fixed, words));
        }
    }
    sections
}

fn recommendation(card: &Node, fixed: &[&Node], words: &Words) -> Option<Section> {
    let NodeKind::Recommendation {
        status,
        effort,
        values,
    } = &card.content.kind
    else {
        return None;
    };
    let written = &words.report.written;
    let lines = &written.fix;
    let own = BTreeSet::from([card.id]);
    let mut sentences = Vec::new();
    if !card.content.body.trim().is_empty() {
        sentences.push(Sentence {
            text: card.content.body.clone(),
            rests_on: own.clone(),
            about: About::card(card.id),
        });
    }
    let status = match status {
        FixStatus::Open => &lines.open,
        FixStatus::Done => &words.report.fixes.done,
        FixStatus::Worked => &words.report.fixes.worked,
    };
    sentences.push(Sentence {
        text: fill(&lines.status, &[("status", status)]),
        rests_on: own.clone(),
        about: About::kind("status"),
    });
    let effort = effort.trim();
    if !effort.is_empty() {
        let effort = effort.strip_suffix('.').unwrap_or(effort);
        sentences.push(Sentence {
            text: fill(&lines.effort, &[("effort", effort)]),
            rests_on: own.clone(),
            about: About::kind("effort"),
        });
    }
    let titles: Vec<String> = fixed.iter().map(|it| title_of(it)).collect();
    let titles = written.list.of(&titles, usize::MAX);
    sentences.push(Sentence {
        text: fill(&lines.fixes, &[("titles", &titles)]),
        rests_on: own
            .into_iter()
            .chain(fixed.iter().map(|it| it.id))
            .collect(),
        about: About::kind("fixes"),
    });
    let columns = [&lines.what, &lines.before, &lines.after].map(|name| Column {
        name: name.clone(),
        is_number: false,
    });
    let rows = values
        .iter()
        .map(|it| [&it.what, &it.before, &it.after].map(Cell::plain).into());
    let table = (!values.is_empty()).then(|| Table {
        columns: columns.into(),
        rows: rows.collect(),
        note: None,
    });
    Some(Section {
        place: Place::Recommendation { node: card.id },
        heading: card.content.title.clone(),
        sentences,
        tables: table.into_iter().collect(),
    })
}
