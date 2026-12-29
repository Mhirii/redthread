//! Puts the incidents of a run on the board, one card each. What is there already stays as it is.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use super::{
    Amount, BatchKind, Beside, Board, Consequence, ElementId, Home, HypothesisWords, Level,
    Measured, NodeContent, NodeId, NodeKind, ObservedTime, Op, OpRecord, Part, ProblemId, RunId,
    SHORT_TEXT_CHARS, SymptomPhase, TITLE_CHARS, TimeSource,
};
use crate::{
    FailureCode, Figures, Incident, Limit, Measure, Millis, Phase, SampleOf, ScriptElement, Sign,
    Signal, Skipped, TimeWindow, Timeout, UserId,
};

/// The most of a name in a title, so that the rest of the sentence always fits.
pub(super) const NAME_IN_TITLE: usize = 120;
/// Percent by which two times can differ and still be one timeout.
const SAME_TIME: u64 = 5;

/// What the analysis says about a run, as far as its cards need it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Findings {
    pub run: RunId,
    pub phases: Vec<Phase>,
    pub incidents: Vec<Incident>,
    /// Over the whole run.
    pub skipped: Vec<Skipped>,
    /// Every analyzed run of the campaign, in their order. This one is always there.
    pub runs: Vec<RunFigures>,
    /// Its metrics.
    #[serde(default)]
    pub beside: Beside,
}

/// What was measured in one run.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RunFigures {
    pub run: RunId,
    /// In the order of the script, each one after its parent. Empty without a script.
    pub elements: Vec<ScriptElement>,
    /// Over the whole run.
    pub figures: Vec<Figures>,
}

/// The incident that a card was made for. It is kept when the card is removed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct IncidentCard {
    pub card: NodeId,
    pub run: RunId,
    /// The names from the thread group down to the request. IDs differ from script to script.
    pub path: Vec<String>,
    pub signal: Signal,
    pub window: TimeWindow,
}

/// The sentences for titles, with `{name}` and `{count}`, and what the numbers are called.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct IncidentWords {
    pub fails: String,
    pub more_fail: String,
    pub slow: String,
    pub more_slow: String,
    pub fewer: String,
    pub more_fewer: String,
    pub error_rate: String,
    pub average: String,
    /// With `{percent}`.
    pub percentile: String,
    pub throughput: String,
    /// Why two cards are suggested to be the same problem again.
    pub came_back: String,
    /// Why a card is suggested to go.
    pub is_gone: String,
    /// What can go wrong with the load generator.
    pub out_of_memory: String,
    pub out_of_ports: String,
    pub lost_remote: String,
    /// The name of the lines of its log.
    pub from_log: String,
    pub hypotheses: HypothesisWords,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct NewCards {
    /// Empty when every incident has its card.
    pub ops: Vec<Op>,
    /// One for each card that the ops add.
    pub cards: Vec<IncidentCard>,
}

/// The changes that give every incident a card, for the person who asked. `known` holds the cards
/// made before in this campaign. `log` holds every record of the board, and may be empty while all
/// of the run's known cards are on it.
pub fn cards_for_incidents(
    board: &Board,
    user: UserId,
    findings: &Findings,
    known: &[IncidentCard],
    log: &[OpRecord],
    words: &IncidentWords,
    mut new_id: impl FnMut() -> u128,
) -> NewCards {
    let script = Script::of(findings);
    let mut new = NewCards::default();
    let mut problems: Vec<(IncidentCard, ProblemId)> = Vec::new();
    for incident in &findings.incidents {
        let Some(main) = main_sign(incident) else {
            continue;
        };
        let mut card = script.card(incident, main);
        card.card = match card.made_before(board, known, &new.cards) {
            None => NodeId(new_id()),
            Some(id) if !board.nodes.contains_key(&id) && went_with_an_undo(log, id) => id,
            Some(_) => continue,
        };

        let title = script.title(incident, main, words);
        let there = script.problem_on(&card, board, user, known);
        let there = there.or_else(|| {
            let mut made = problems.iter();
            made.find(|(it, _)| script.are_one_problem(it, &card))
                .map(|(_, id)| *id)
        });
        let problem = there.unwrap_or_else(|| {
            let id = ProblemId(new_id());
            new.ops.push(Op::AddProblem {
                id,
                name: title.clone(),
                place: None,
            });
            id
        });
        problems.push((card.clone(), problem));
        new.ops.push(Op::AddNode {
            id: card.card,
            home: Some(Home {
                problem,
                place: None,
            }),
            level: Some(Level::Internal),
            content: NodeContent {
                title,
                body: String::new(),
                kind: script.symptom(incident, main, words),
                by_person: BTreeSet::new(),
            },
        });
        new.cards.push(card);
    }
    new
}

/// The worst one of what the incident is about.
pub(super) fn main_sign(incident: &Incident) -> Option<&Sign> {
    let mut signs = incident.signs.iter();
    let worst = signs.find(|it| it.measure.signal() == incident.signal);
    worst.or(incident.signs.first())
}

impl IncidentCard {
    pub(super) fn is_like(&self, other: &Self) -> bool {
        self.path == other.path && self.signal == other.signal
    }

    /// The card of the same incident: the one that shares the most time. `just_made` holds those
    /// of this batch, which can bring back a card once.
    pub(super) fn made_before(
        &self,
        board: &Board,
        known: &[Self],
        just_made: &[Self],
    ) -> Option<NodeId> {
        let same = known
            .iter()
            .filter(|it| it.run == self.run && it.is_like(self));
        let free = same.filter(|it| just_made.iter().all(|made| made.card != it.card));
        let shared = free.filter_map(|it| Some((shared(it.window, self.window)?, it)));
        // Of two that both cover it, the one with exactly its time.
        let best = shared.max_by_key(|(time, it)| {
            let is_exact = it.window == self.window;
            (*time, is_exact, board.nodes.contains_key(&it.card))
        });
        best.map(|(_, it)| it.card)
    }
}

/// How long two windows overlap. `None` when they don't.
pub(super) fn shared(a: TimeWindow, b: TimeWindow) -> Option<i64> {
    let start = a.start().max(b.start()).as_millis();
    let end = a.end().min(b.end()).as_millis();
    (start < end || a == b).then(|| end - start)
}

/// Whether undo took this card off the board, and not a person who didn't want it.
pub(super) fn went_with_an_undo(log: &[OpRecord], card: NodeId) -> bool {
    let removes = |part: &Part| matches!(part, Part::Node { id, was: Some(_) } if *id == card);
    let mut newest = log.iter().rev();
    newest
        .find(|record| record.before.iter().any(removes))
        .is_some_and(|record| matches!(record.batch_kind, BatchKind::Undo { .. }))
}

/// What a sentence says about an incident.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Trouble {
    Fails,
    Slow,
    Fewer,
}

impl Trouble {
    pub fn of(measure: Measure) -> Self {
        match measure {
            Measure::Errors | Measure::Limit(Limit::ErrorRate(_)) => Self::Fails,
            Measure::Limit(_) | Measure::Percentile(_) => Self::Slow,
            Measure::Throughput => Self::Fewer,
        }
    }
}

/// The elements of one run, to look up by ID.
pub(super) struct Elements<'a> {
    all: &'a [ScriptElement],
    at: BTreeMap<ElementId, usize>,
}

impl<'a> Elements<'a> {
    pub(super) fn of(run: &'a RunFigures) -> Self {
        let ids = run.elements.iter().enumerate();
        Self {
            all: &run.elements,
            at: ids.map(|(at, element)| (element.id, at)).collect(),
        }
    }

    fn get(&self, id: ElementId) -> Option<&'a ScriptElement> {
        self.at.get(&id).and_then(|at| self.all.get(*at))
    }

    /// The element and everything around it, from the inside out.
    fn upwards(&self, id: ElementId) -> impl Iterator<Item = &'a ScriptElement> {
        std::iter::successors(self.get(id), |it| self.get(it.parent?))
    }

    pub(super) fn path(&self, of: &SampleOf) -> Vec<String> {
        let id = match of {
            SampleOf::Label(label) => return vec![label.clone()],
            SampleOf::Element(id) => *id,
        };
        let mut path: Vec<String> = self.upwards(id).map(|it| it.name.clone()).collect();
        path.reverse();
        path
    }

    fn name<'b>(&self, of: &'b SampleOf) -> &'b str
    where
        'a: 'b,
    {
        match of {
            SampleOf::Label(label) => label,
            SampleOf::Element(id) => self.get(*id).map_or("", |it| &it.name),
        }
    }
}

/// The findings, with their elements by ID.
pub(super) struct Script<'a> {
    findings: &'a Findings,
    /// For each run in the findings.
    runs: Vec<(&'a RunFigures, Elements<'a>)>,
    own: Elements<'a>,
}

impl<'a> Script<'a> {
    pub(super) fn of(findings: &'a Findings) -> Self {
        let runs = findings.runs.iter();
        let runs: Vec<_> = runs.map(|run| (run, Elements::of(run))).collect();
        let own = findings.runs.iter().find(|it| it.run == findings.run);
        let own = own.map_or(
            Elements {
                all: &[],
                at: BTreeMap::new(),
            },
            Elements::of,
        );
        Self {
            findings,
            runs,
            own,
        }
    }

    pub(super) fn path(&self, of: &SampleOf) -> Vec<String> {
        self.own.path(of)
    }

    pub(super) fn name<'b>(&'b self, of: &'b SampleOf) -> &'b str {
        self.own.name(of)
    }

    /// The problem of the newest card about the same, in any run, that this person sees.
    fn problem_on(
        &self,
        card: &IncidentCard,
        board: &Board,
        user: UserId,
        known: &[IncidentCard],
    ) -> Option<ProblemId> {
        let like = known.iter().filter(|it| self.are_one_problem(it, card));
        let seen = like.filter_map(|it| board.node_for(Some(user), it.card).ok());
        let newest = seen.max_by_key(|node| node.added.seq)?;
        newest.home.map(|home| home.problem)
    }

    /// The same user action has the same trouble, in any scenario.
    fn are_one_problem(&self, one: &IncidentCard, other: &IncidentCard) -> bool {
        one.signal == other.signal
            && (one.path == other.path || self.named(one) == self.named(other))
    }

    /// The user action around what a card is about, or that itself, without its number.
    fn named<'b>(&'b self, card: &'b IncidentCard) -> &'b str {
        let mut runs = self.runs.iter();
        let run = runs.find(|(run, _)| run.run == card.run);
        let action = run.and_then(|(_, elements)| {
            let mut all = elements.all.iter();
            let it = all.find(|it| elements.path(&SampleOf::Element(it.id)) == card.path)?;
            elements.upwards(it.id).find(|it| it.is_user_action)
        });
        let own = card.path.last().map_or("", String::as_str);
        without_number(action.map_or(own, |it| &it.name))
    }

    /// What there is to know about the card of this incident, before it has one.
    pub(super) fn card(&self, incident: &Incident, main: &Sign) -> IncidentCard {
        IncidentCard {
            card: NodeId(0),
            run: self.findings.run,
            path: self.path(&main.of),
            signal: incident.signal,
            window: incident.window,
        }
    }

    /// The time after which at least half of what failed first was given up, with the request that
    /// did so most. A few requests that take as long as each other don't explain all the others.
    pub(super) fn gave_up<'b>(&self, incident: &'b Incident) -> Option<&'b Timeout> {
        let first = incident.codes.iter().filter(|it| !it.is_consequence);
        let first: u64 = first.map(|it| it.failures).sum();
        // Without codes, the results only have user actions.
        let all = if first == 0 { incident.samples } else { first };
        let counts = |it: &&Timeout| {
            let mut signs = incident.signs.iter();
            let fails =
                signs.any(|sign| sign.of == it.of && Trouble::of(sign.measure) == Trouble::Fails);
            fails && (first == 0 || !self.is_user_action(&it.of))
        };
        let timeouts: Vec<&Timeout> = incident.timeouts.iter().filter(counts).collect();
        // The first of several, so that it is the same one every time.
        let most = timeouts.iter().rev().max_by_key(|it| it.failures)?;
        let same = timeouts
            .iter()
            .filter(|it| it.after.0.abs_diff(most.after.0) * 100 <= most.after.0 * SAME_TIME);
        let same: u64 = same.map(|it| it.failures).sum();
        (same > 0 && same * 2 >= all).then_some(most)
    }

    fn is_user_action(&self, of: &SampleOf) -> bool {
        match of {
            SampleOf::Element(id) => self.own.get(*id).is_some_and(|it| it.is_user_action),
            SampleOf::Label(_) => false,
        }
    }

    /// Whether an incident is about this request and nothing else.
    pub(super) fn is_only_about(&self, incident: &Incident, of: &SampleOf) -> bool {
        let subject = self.subject(of);
        main_sign(incident).is_some_and(|main| main.of == *of)
            && incident
                .signs
                .iter()
                .all(|it| self.subject(&it.of) == subject)
    }

    /// A user action says more in a title than one of its requests.
    fn title(&self, incident: &Incident, main: &Sign, words: &IncidentWords) -> String {
        let trouble = Trouble::of(main.measure);
        let signs = incident.signs.iter();
        let same = signs.filter(|it| Trouble::of(it.measure) == trouble);
        let subjects: BTreeSet<SampleOf> = same.map(|it| self.subject(&it.of)).collect();
        let more = subjects.len().saturating_sub(1);
        let sentence = match (trouble, more) {
            (Trouble::Fails, 0) => &words.fails,
            (Trouble::Fails, _) => &words.more_fail,
            (Trouble::Slow, 0) => &words.slow,
            (Trouble::Slow, _) => &words.more_slow,
            (Trouble::Fewer, 0) => &words.fewer,
            (Trouble::Fewer, _) => &words.more_fewer,
        };
        let name = self.subject_name(&main.of);
        let title = sentence
            .replace("{count}", &more.to_string())
            .replace("{name}", &name);
        shorten(&title, TITLE_CHARS)
    }

    /// What it is called in a title.
    pub(super) fn subject_name(&self, of: &SampleOf) -> String {
        let subject = self.subject(of);
        name_in_title(self.own.name(&subject))
    }

    /// The user action around it, or the thing itself.
    fn subject(&self, of: &SampleOf) -> SampleOf {
        let SampleOf::Element(id) = of else {
            return of.clone();
        };
        let mut around = self.own.upwards(*id);
        let action = around.find(|it| it.is_user_action);
        SampleOf::Element(action.map_or(*id, |it| it.id))
    }

    pub(super) fn symptom(
        &self,
        incident: &Incident,
        main: &Sign,
        words: &IncidentWords,
    ) -> NodeKind {
        let phases = incident.phases.iter();
        let phases = phases.filter_map(|at| self.findings.phases.get(*at));
        let mut named = BTreeSet::new();
        let names = incident.signs.iter().map(|it| self.own.name(&it.of));
        let names = names.filter(|name| !name.trim().is_empty() && named.insert(*name));
        let shown = shown(incident, main);
        NodeKind::Symptom {
            run: self.findings.run,
            time: Some(ObservedTime {
                window: incident.window,
                source: TimeSource::Data,
                whole_test: shown.whole_test && shown.window == incident.window,
            }),
            measured: Some(self.measured(incident, main, words)),
            consequences: self.consequences(incident),
            phases: phases
                .map(|phase| SymptomPhase {
                    kind: phase.kind,
                    window: phase.window,
                })
                .collect(),
            affected: names.map(|name| shorten(name, SHORT_TEXT_CHARS)).collect(),
            codes: codes(incident),
            cut_off: self.gave_up(incident).map(|timeout| timeout.after),
        }
    }

    /// The number of the main sign. If the same request also broke a limit about the same thing,
    /// it is that number, with its limit.
    fn measured(&self, incident: &Incident, main: &Sign, words: &IncidentWords) -> Measured {
        let shown = shown(incident, main);
        let is_limit = matches!(shown.measure, Measure::Limit(_));
        // The windows of both can differ in length, so another number alone doesn't mean that some
        // of it failed because of something else.
        let has_later =
            matches!(&main.of, SampleOf::Element(id) if incident.consequences.contains_key(id));
        let is_less = matches!(
            (main.worst, shown.worst),
            (Amount::Share { ratio: less }, Amount::Share { ratio: all }) if less < all
        );
        let without = main.measure == Measure::Errors && has_later && is_less;
        let path = self.path(&main.of);
        let per_run = self.runs.iter().filter_map(|(run, elements)| {
            let mut figures = run.figures.iter();
            let same = figures.find(|it| elements.path(&it.of) == path)?;
            Some((run.run, over_the_run(same, shown.measure)?))
        });
        Measured {
            metric: shorten(&metric(shown.measure, words), SHORT_TEXT_CHARS),
            value: shown.worst,
            limit: is_limit.then_some(shown.normal),
            per_run: per_run.collect(),
            without_consequences: without.then_some(main.worst),
            normal: (!is_limit).then_some(shown.normal),
        }
    }

    /// In the order of the script.
    fn consequences(&self, incident: &Incident) -> Vec<Consequence> {
        let skipped = self.skipped(incident);
        let ids = incident.consequences.keys().chain(skipped.keys());
        let ids: BTreeSet<ElementId> = ids.copied().collect();
        let mut ids: Vec<ElementId> = ids.into_iter().collect();
        ids.sort_by_key(|id| self.own.at.get(id));
        let count = |of: &BTreeMap<_, u64>, id| of.get(&id).copied().unwrap_or_default();
        let consequence = |id| Consequence {
            element: Some(id),
            name: shorten(self.own.name(&SampleOf::Element(id)), SHORT_TEXT_CHARS),
            failed_samples: count(&incident.consequences, id),
            skipped_samples: count(&skipped, id),
            via: Vec::new(),
        };
        ids.into_iter().map(consequence).collect()
    }

    /// What never ran because of this. The counts are those of the whole run, so they are left out
    /// when another incident can have a part in them.
    fn skipped(&self, incident: &Incident) -> BTreeMap<ElementId, u64> {
        let fails = |incident: &Incident, id: ElementId| {
            let mut signs = incident.signs.iter();
            let is_it = |it: &Sign| {
                it.of == SampleOf::Element(id) && Trouble::of(it.measure) == Trouble::Fails
            };
            incident.consequences.contains_key(&id) || signs.any(is_it)
        };
        let mut skipped = BTreeMap::new();
        for one in &self.findings.skipped {
            let all = self.findings.incidents.iter();
            let share = all.filter(|it| fails(it, one.because_of)).count();
            if share == 1 && fails(incident, one.because_of) {
                *skipped.entry(one.element).or_default() += one.times;
            }
        }
        skipped
    }
}

/// Without the words that JMeter puts before the name of an error of its own.
fn codes(incident: &Incident) -> Vec<FailureCode> {
    let plain = |one: &FailureCode| {
        let code = one.code.strip_prefix("Non HTTP response code: ");
        let class = code.map(|class| class.rsplit('.').next().unwrap_or(class));
        let message = one.message.strip_prefix("Non HTTP response message: ");
        FailureCode {
            code: shorten(class.unwrap_or(&one.code), SHORT_TEXT_CHARS),
            message: shorten(message.unwrap_or(&one.message), SHORT_TEXT_CHARS),
            ..one.clone()
        }
    };
    incident.codes.iter().map(plain).collect()
}

/// The sign that the number on the card of an incident is from. A limit that the same request broke
/// about the same thing goes before the main sign.
fn shown<'a>(incident: &'a Incident, main: &'a Sign) -> &'a Sign {
    let is_limit = |it: &Sign| matches!(it.measure, Measure::Limit(_));
    // The value of the whole test doesn't belong to a shorter time.
    let is_longer = |it: &Sign| it.whole_test && it.window != incident.window;
    let same = incident.signs.iter().filter(|it| {
        let is_same_trouble = Trouble::of(it.measure) == Trouble::of(main.measure);
        it.of == main.of && is_same_trouble && !is_longer(it)
    });
    let broken = same.clone().find(|it| is_limit(it));
    let own = || same.clone().next().filter(|_| is_longer(main));
    broken.or_else(own).unwrap_or(main)
}

/// What the number on the card of an incident measures.
pub(super) fn shown_measure(incident: &Incident, main: &Sign) -> Measure {
    shown(incident, main).measure
}

fn metric(measure: Measure, words: &IncidentWords) -> String {
    match measure {
        Measure::Errors | Measure::Limit(Limit::ErrorRate(_)) => words.error_rate.clone(),
        Measure::Limit(Limit::Average(_)) => words.average.clone(),
        Measure::Limit(Limit::Percentile(one, _)) | Measure::Percentile(one) => {
            let percent = one.percent().to_string();
            words.percentile.replace("{percent}", &percent)
        }
        Measure::Throughput => words.throughput.clone(),
    }
}

/// The same number over a whole run. `None` when it wasn't worked out.
pub(super) fn over_the_run(figures: &Figures, measure: Measure) -> Option<Amount> {
    let millis = match measure {
        Measure::Errors | Measure::Limit(Limit::ErrorRate(_)) => {
            let ratio = figures.error_rate();
            return Some(Amount::Share { ratio });
        }
        Measure::Limit(Limit::Average(_)) => {
            Millis(u64::try_from(figures.average().as_millis()).ok()?)
        }
        Measure::Limit(Limit::Percentile(one, _)) | Measure::Percentile(one) => {
            *figures.percentiles.get(&one)?
        }
        // It is per thread, which no figure is.
        Measure::Throughput => return None,
    };
    Some(Amount::Time { millis })
}

/// Many scripts number their user actions, as in `T01_Login`, `S02_03_Login` or `S04-03 - Login`.
pub fn without_number(name: &str) -> &str {
    std::iter::successors(Some(name.trim()), |name| after_number(name))
        .last()
        .unwrap_or(name)
}

/// What follows a number in front, with up to three letters before it and something to separate it.
fn after_number(name: &str) -> Option<&str> {
    let number = name.trim_start_matches(|c: char| c.is_ascii_alphabetic());
    let rest = number.trim_start_matches(|c: char| c.is_ascii_digit());
    let named = rest.trim_start_matches(|c: char| c.is_whitespace() || "_-.:)".contains(c));
    let between = rest.strip_suffix(named)?;
    let (letters, digits) = (name.len() - number.len(), number.len() - rest.len());
    let is_separated = if between.trim().is_empty() {
        // "2 factors" is a name, and "S2 Login" isn't.
        !between.is_empty() && (digits > 1 || (digits == 1 && letters > 0))
    } else {
        digits > 0
    };
    let has_name = named.contains(char::is_alphabetic);
    (letters <= 3 && is_separated && has_name).then_some(named)
}

/// As the title of a card has it.
pub fn name_in_title(name: &str) -> String {
    shorten(without_number(name), NAME_IN_TITLE)
}

pub(super) fn shorten(text: &str, most: usize) -> String {
    if text.chars().count() <= most {
        return text.to_owned();
    }
    let kept: String = text.chars().take(most.saturating_sub(1)).collect();
    format!("{}…", kept.trim_end())
}
