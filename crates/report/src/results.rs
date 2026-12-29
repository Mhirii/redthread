//! What each run measured. All of it comes from its results, never from a card.

use std::collections::BTreeSet;

use redthread_core::{
    Amount, AnalysisResult, Began, Breaks, Course, Difference, Figures, Incident, Limit, Measure,
    Millis, NoteKind, Outcome, Percentile, Ratio, ReportVersion, SampleKind, SampleOf, Scenario,
    ScenarioRow, Sign, Signal, TimeWindow, Totals, Trouble,
};

use crate::facts::{Facts, ReportRun};
use crate::names::Names;
use crate::numbers::{Clock, beside, count, metric, percent, seconds};
use crate::summary::MOST_NAMES;
use crate::verdict::Verdict;
use crate::words::{Words, fill};
use crate::{About, Cell, Column, Place, Section, Sentence, Table};

/// How many incidents, and how many comparisons, a run or scenario tells of.
const MOST: usize = 3;

pub(crate) fn results(facts: &Facts, words: &Words) -> Vec<Section> {
    let runs = facts.runs.iter();
    runs.flat_map(|run| Writer::new(facts, run, words).sections())
        .collect()
}

/// Which elements a section is about.
enum Scope<'a> {
    All,
    Only(BTreeSet<&'a SampleOf>),
    /// Those of no scenario, such as what runs before the test.
    Except(BTreeSet<&'a SampleOf>),
}

impl Scope<'_> {
    fn has(&self, of: &SampleOf) -> bool {
        match self {
            Self::All => true,
            Self::Only(rows) => rows.contains(of),
            Self::Except(rows) => !rows.contains(of),
        }
    }
}

struct Writer<'a> {
    run: &'a ReportRun,
    verdict: Verdict,
    result: &'a AnalysisResult,
    names: Names<'a>,
    baseline: Option<String>,
    is_client: bool,
    /// A client gets a row for each user action, and none for the requests inside.
    only_actions: bool,
    /// What has a limit of its own. The client agreed to it by name.
    limited: BTreeSet<SampleOf>,
    clock: Clock<'a>,
    words: &'a Words,
}

impl<'a> Writer<'a> {
    fn new(facts: &'a Facts<'a>, run: &'a ReportRun, words: &'a Words) -> Self {
        let result = &run.result;
        let against = result.judged.as_ref().and_then(|it| it.against.as_ref());
        let names = Names::of(result);
        let baseline = against.and_then(|against| {
            let mut runs = facts.runs.iter();
            runs.find(|it| it.id == against.baseline)
        });
        Self {
            run,
            verdict: Verdict::of(run, facts),
            result,
            is_client: facts.sight.version == ReportVersion::Client,
            limited: limited(result),
            only_actions: facts.sight.version == ReportVersion::Client && names.has_actions(),
            names,
            baseline: baseline.map(|it| it.called(words)),
            clock: facts.clock(),
            words,
        }
    }

    /// The whole run, and then each scenario when there is more than one. No sentence is in both.
    fn sections(&self) -> Vec<Section> {
        let named = self.result.scenarios.iter();
        let named: Vec<&Scenario> = named.filter(|it| it.name.is_some()).collect();
        let whole = self.result.scenarios.iter().find(|it| it.name.is_none());
        if named.len() < 2 {
            let scenario = whole.or(named.first().copied());
            let table = match scenario {
                Some(scenario) => self.table(scenario.all.as_ref(), &scenario.rows),
                None => self.table_of_figures(),
            };
            return vec![self.section(None, &Scope::All, table)];
        }
        let rows = |it: &'a Scenario| it.rows.iter().map(|row| &row.of);
        let all = named.iter().flat_map(|it| rows(it)).collect();
        let whole = self.table_of_scenarios(whole, &named);
        let mut sections = vec![self.section(None, &Scope::Except(all), whole)];
        for scenario in named {
            let table = self.table(scenario.all.as_ref(), &scenario.rows);
            let scope = Scope::Only(rows(scenario).collect());
            sections.push(self.section(scenario.name.clone(), &scope, table));
        }
        sections
    }

    fn section(&self, scenario: Option<String>, scope: &Scope, table: Option<Table>) -> Section {
        let mut sentences = Vec::new();
        if scenario.is_none() {
            sentences.extend(self.never_arrived());
            let verdict = self.verdict.alone(self.words);
            sentences.push(Sentence::measured(About::kind("verdict"), verdict));
        }
        sentences.extend(self.sentences(scope));
        if scenario.is_none() {
            sentences.extend(self.left_out());
        }
        Section {
            heading: scenario
                .clone()
                .unwrap_or_else(|| self.run.called(self.words)),
            place: Place::Results {
                run: self.run.id,
                scenario,
            },
            sentences,
            tables: table.into_iter().collect(),
        }
    }

    fn name(&self, of: &SampleOf) -> Option<String> {
        self.names
            .clear(of, &self.words.report.written.results.within)
    }

    /// Whether it is a request in a user action, which says nothing to a client.
    fn is_inside(&self, of: &SampleOf) -> bool {
        self.only_actions
            && !self.names.is_action(of)
            && !self.limited.contains(of)
            && !self.names.around(of).is_empty()
    }

    /// The name for a sentence.
    fn told(&self, of: &SampleOf) -> Option<String> {
        if !self.is_inside(of) {
            return self.name(of);
        }
        let action = self.name(self.names.around(of).first()?)?;
        let line = &self.words.report.written.results.one_of_its;
        Some(fill(line, &[("action", &action)]))
    }

    /// The sign that a sentence is about. For a client, that of the user action around it with the
    /// same kind of trouble, when there is one.
    fn subject<'b>(&self, sign: &'b Sign, signs: &'b [Sign]) -> &'b Sign {
        if !self.is_inside(&sign.of) {
            return sign;
        }
        let around = self.names.around(&sign.of).into_iter();
        let same = |of: &SampleOf| {
            let trouble = Trouble::of(sign.measure);
            let mut signs = signs.iter();
            signs.find(|it| it.of == *of && Trouble::of(it.measure) == trouble)
        };
        around.filter_map(same).next().unwrap_or(sign)
    }

    /// Its own limit, or that of a user action around it, for the same kind of trouble. An incident
    /// joins what happened at the same time, so the limit of something else says nothing about it.
    fn limit_of<'b>(&self, sign: &'b Sign, incident: &'b Incident) -> Option<&'b Sign> {
        let trouble = Trouble::of(sign.measure);
        let around = self.names.around(&sign.of);
        let mut covering = [&sign.of].into_iter().chain(around);
        covering.find_map(|of| {
            let mut signs = incident.signs.iter();
            signs.find(|it| {
                // The value of the whole test doesn't belong to a shorter time.
                let is_longer = it.whole_test && it.window != incident.window;
                let is_limit = matches!(it.measure, Measure::Limit(_)) && !is_longer;
                is_limit && it.of == *of && Trouble::of(it.measure) == trouble
            })
        })
    }

    /// A slow moment that is far below every limit, and that ended.
    fn is_short_moment(&self, incident: &Incident) -> bool {
        let is_slow = |it: &&Sign| Trouble::of(it.measure) == Trouble::Slow;
        let is_about_times = incident.signal == Signal::Latency;
        let mut slow = incident.signs.iter().filter(is_slow).peekable();
        is_about_times
            && incident.breaks == Breaks::Nothing
            && incident.course != Course::Shift
            && slow.peek().is_some()
            && slow.all(|it| {
                let worst = millis(it.worst);
                let lowest = self.lowest_limit(&it.of);
                worst.zip(lowest).is_some_and(|(it, most)| it * 2 <= most)
            })
    }

    /// The lowest one for a time that covers it.
    fn lowest_limit(&self, of: &SampleOf) -> Option<u128> {
        let around = self.names.around(of);
        let covering: Vec<&SampleOf> = [of].into_iter().chain(around).collect();
        let judged = self.result.judged.iter();
        let verdicts = judged.flat_map(|it| &it.verdicts.verdicts);
        let covering = verdicts.filter(|it| covering.contains(&&SampleOf::Element(it.element)));
        let times = covering.filter_map(|it| match it.limit {
            Limit::Average(most) | Limit::Percentile(_, most) => Some(u128::from(most.0)),
            Limit::ErrorRate(_) => None,
        });
        times.min()
    }

    fn list(&self, names: &[String]) -> String {
        self.words.report.written.list.of(names, MOST_NAMES)
    }

    /// The failures of the load generator itself. The numbers still count them, so it is said first.
    fn never_arrived(&self) -> Option<Sentence> {
        let own = self.result.own_failures;
        let line = &self.words.report.written.results.never_arrived;
        let line = line.of(usize::try_from(own).unwrap_or(usize::MAX));
        let text = fill(line, &[("count", &count(own))]);
        (own > 0).then(|| Sentence::measured(About::kind("never_arrived"), text))
    }

    /// The time that a person took out of the numbers of this run.
    fn left_out(&self) -> impl Iterator<Item = Sentence> {
        let line = &self.words.report.written.results.left_out;
        self.result.left_out.iter().map(move |window| {
            let (start, end) = self.clock.hours(*window);
            let about = About::kind("left_out").with(window.start().as_millis());
            Sentence::measured(about, fill(line, &[("start", &start), ("end", &end)]))
        })
    }

    /// This kind of sentence about one request or user action.
    fn about(&self, kind: &str, of: &SampleOf) -> About {
        let path = self.names.path(of).into_iter();
        path.fold(About::kind(kind), About::with)
    }

    fn sentences(&self, scope: &Scope) -> Vec<Sentence> {
        let Some(judged) = &self.result.judged else {
            return Vec::new();
        };
        let lines = &self.words.report.written.results;
        let mut texts = Vec::new();
        let incidents = judged.detected.incidents.iter();
        let incidents = incidents.filter_map(|it| self.incident(it, scope));
        for incident in incidents.take(MOST) {
            texts.extend(incident);
        }
        for note in &judged.detected.notes {
            if note.kind == NoteKind::WarmUp {
                continue;
            }
            let mut signs = note
                .signs
                .iter()
                .map(|it| &self.subject(it, &note.signs).of);
            let names = self.named(signs.clone(), scope);
            let first = signs.find(|of| scope.has(of) && self.name(of).is_some());
            let Some(first) = first else {
                continue;
            };
            let users = count(note.users);
            let line = match note.users {
                0 => &lines.slower_unknown,
                _ => &lines.slower_with_users,
            };
            let values = [("request", self.list(&names)), ("users", users)];
            let values = values
                .each_ref()
                .map(|(name, value)| (*name, value.as_str()));
            let start = note.window.start().as_millis();
            let about = self.about("slower_with_users", first).with(start);
            texts.push(Sentence::measured(about, fill(line, &values)));
        }
        texts.extend(self.compared(scope));
        let verdicts = judged.verdicts.verdicts.iter();
        let few = verdicts.filter(|it| it.run.outcome == Outcome::TooFew);
        let few: Vec<SampleOf> = few.map(|it| SampleOf::Element(it.element)).collect();
        let few = self.named(few.iter(), scope);
        if !few.is_empty() {
            let text = fill(&lines.too_few, &[("action", &self.list(&few))]);
            texts.push(Sentence::measured(About::kind("too_few"), text));
        }
        texts
    }

    /// Each name once.
    fn named<'b>(&self, all: impl Iterator<Item = &'b SampleOf>, scope: &Scope) -> Vec<String> {
        let mut names = Vec::new();
        for name in all
            .filter(|of| scope.has(of))
            .filter_map(|of| self.told(of))
        {
            if !names.contains(&name) {
                names.push(name);
            }
        }
        names
    }

    fn incident(&self, incident: &Incident, scope: &Scope) -> Option<Vec<Sentence>> {
        let written = &self.words.report.written;
        let lines = &written.results;
        if self.is_client && self.is_short_moment(incident) {
            return None;
        }
        let signs = || incident.signs.iter();
        // The worst sign gives the incident its name, and a limit says more than what is usual.
        let main = signs().find(|it| it.measure.signal() == incident.signal);
        let main = main.or(incident.signs.first())?;
        let subject = self.subject(main, &incident.signs);
        let sign = self.limit_of(subject, incident).unwrap_or(subject);
        if !scope.has(&sign.of) {
            return None;
        }
        let request = self.told(&sign.of)?;
        let (value, limit) = beside(sign.worst, sign.normal, &written.amounts);
        let line = match sign.measure {
            _ if sign.whole_test => &lines.whole_test,
            Measure::Throughput => &lines.fell,
            _ => &lines.reached,
        };
        let when = self.when(sign.window);
        let metric = metric(sign.measure, &written.metrics);
        let values = [
            ("when", when.as_str()),
            ("metric", &metric),
            ("request", &request),
            ("value", &value),
        ];
        let mut text = fill(line, &values);
        if matches!(sign.measure, Measure::Limit(_)) {
            text = format!("{text} {}", fill(&lines.allowed, &[("limit", &limit)]));
        }
        // By what the incident is about, and not by the limit that is told, which can change.
        let about = |kind| {
            let start = incident.window.start().as_millis();
            let about = self.about(kind, &main.of);
            about.with(word(incident.signal)).with(start)
        };
        let mut texts = vec![Sentence::measured(about("incident"), text)];
        let began = incident.began.as_ref();
        if let Some(text) = began.and_then(|began| self.began(began, &sign.of)) {
            texts.push(Sentence::measured(about("failed"), text));
        }
        Some(texts)
    }

    /// The request in which most later failures began. `told` is what the sentence before is about. It can be
    /// in another scenario, because an incident is only told once.
    fn began(&self, began: &Began, told: &SampleOf) -> Option<String> {
        let lines = &self.words.report.written.results;
        let of = SampleOf::Element(began.request);
        let request = self.told(&of)?;
        let line = if of == *told {
            &lines.began_here
        } else {
            &lines.began
        };
        let message = if !self.is_client { &began.message } else { "" };
        let code = named(&began.code, message);
        let code = code.map(|code| fill(&lines.most_often, &[("code", &code)]));
        let many = |count| usize::try_from(count).unwrap_or(usize::MAX);
        let values = [
            ("request", request.as_str()),
            ("count", &count(began.failures)),
            ("code", &code.unwrap_or_default()),
        ];
        let first = fill(line.of(many(began.failures)), &values);
        let later = lines.later.of(many(began.later));
        let later = fill(later, &[("count", &count(began.later))]);
        Some(format!("{first} {later}"))
    }

    fn when(&self, window: TimeWindow) -> String {
        let (start, end) = self.clock.hours(window);
        let line = &self.words.report.written.results.when;
        fill(line, &[("start", &start), ("end", &end)])
    }

    /// With other load, being slower says little, so then there is nothing. User actions, or
    /// requests when no user action differs.
    fn compared(&self, scope: &Scope) -> Vec<Sentence> {
        let judged = self.result.judged.as_ref();
        let against = judged.and_then(|it| it.against.as_ref());
        let (Some(against), Some(baseline)) = (against, &self.baseline) else {
            return Vec::new();
        };
        if !against.same_load {
            return Vec::new();
        }
        let differences = against.comparison.differences.iter();
        let mut found: Vec<(u128, &Difference)> = differences
            .filter(|it| scope.has(&it.of))
            .filter_map(|it| Some((change(it)?, it)))
            .collect();
        if found.iter().any(|(_, it)| self.names.is_action(&it.of)) {
            found.retain(|(_, it)| self.names.is_action(&it.of));
        }
        // The worst first, and what is better at the end.
        found.sort_by_key(|(percent, it)| (it.is_better, std::cmp::Reverse(*percent)));
        let lines = &self.words.report.written.results;
        let mut told = BTreeSet::new();
        let mut texts = Vec::new();
        for (percent, difference) in found {
            let Some(name) = self.told(&difference.of) else {
                continue;
            };
            if texts.len() == MOST || !told.insert(name.clone()) {
                continue;
            }
            let line = if difference.is_better {
                &lines.faster
            } else {
                &lines.slower
            };
            let percent = percent.to_string();
            let values = [
                ("baseline", baseline.as_str()),
                ("action", &name),
                ("percent", &percent),
            ];
            let about = self.about("compared", &difference.of);
            texts.push(Sentence::measured(about, fill(line, &values)));
        }
        texts
    }

    fn columns(&self, first: &str, are_actions: bool) -> Vec<Column> {
        let names = &self.words.report.export.columns;
        let times = if are_actions {
            &names.times
        } else {
            &names.hits
        };
        let numbers = [
            &names.failed,
            times,
            &names.average,
            &names.p90,
            &names.p95,
            &names.p99,
        ];
        let numbers = numbers.map(|name| Column {
            name: name.clone(),
            is_number: true,
        });
        let first = Column {
            name: first.to_owned(),
            is_number: false,
        };
        [first].into_iter().chain(numbers).collect()
    }

    /// `are_actions` when every row counts user actions.
    fn finished(&self, first: &str, are_actions: bool, rows: Vec<Vec<Cell>>) -> Option<Table> {
        let is_over = rows.iter().flatten().any(|cell| cell.is_over);
        let note = is_over.then(|| self.words.report.written.results.over.clone());
        (!rows.is_empty()).then(|| Table {
            columns: self.columns(first, are_actions),
            rows,
            note,
        })
    }

    fn row(&self, name: String, totals: &Shown, broke: &[Limit]) -> Vec<Cell> {
        let none = &self.words.report.results.none;
        let time = |time: Option<Millis>, is_over: bool| Cell {
            text: time.map_or_else(|| none.clone(), seconds),
            is_over,
        };
        let percentile = |percent: u8| {
            broke
                .iter()
                .any(|it| matches!(it, Limit::Percentile(one, _) if one.percent() == percent))
        };
        // One that has no column of its own.
        let is_other = |it: &Limit| matches!(it, Limit::Percentile(one, _) if ![90, 95, 99].contains(&one.percent()));
        let average = broke.iter().any(|it| matches!(it, Limit::Average(_)));
        let failed = broke.iter().any(|it| matches!(it, Limit::ErrorRate(_)));
        vec![
            Cell {
                text: name,
                is_over: broke.iter().any(is_other),
            },
            Cell {
                text: percent(share(totals.failures, totals.samples)),
                is_over: failed,
            },
            Cell::plain(count(totals.samples)),
            time(Some(totals.average), average),
            time(totals.p90, percentile(90)),
            time(totals.p95, percentile(95)),
            time(totals.p99, percentile(99)),
        ]
    }

    fn is_shown(&self, kind: SampleKind) -> bool {
        !self.only_actions || kind == SampleKind::UserAction
    }

    /// What the totals of these rows count: requests only where there is no user action.
    fn all_of(&self, rows: &[ScenarioRow]) -> &str {
        let written = &self.words.report.written.results;
        if rows.iter().any(|it| it.kind == SampleKind::UserAction) {
            &written.all_actions
        } else {
            &written.all_requests
        }
    }

    fn table(&self, all: Option<&Totals>, rows: &[ScenarioRow]) -> Option<Table> {
        let written = &self.words.report.written.results;
        let shown = rows.iter().filter(|it| self.is_shown(it.kind));
        let is_action = |it: &ScenarioRow| it.kind == SampleKind::UserAction;
        let are_actions = rows.iter().any(is_action) && shown.clone().all(is_action);
        let all = all.map(|it| self.row(self.all_of(rows).to_owned(), &it.into(), &[]));
        let rows = shown.filter_map(|row| {
            let name = self.names.long(&row.of, &written.within)?;
            Some(self.row(name, &(&row.totals).into(), &row.broke))
        });
        let rows = all.into_iter().chain(rows).collect();
        self.finished(&self.words.report.results.action, are_actions, rows)
    }

    /// For a result without scenarios. What it doesn't say stays open.
    fn table_of_figures(&self) -> Option<Table> {
        let written = &self.words.report.written.results;
        let judged = self.result.judged.iter();
        let verdicts: Vec<_> = judged.flat_map(|it| &it.verdicts.verdicts).collect();
        let figures = self.result.figures.iter();
        let mut figures: Vec<&Figures> = figures.filter(|it| self.is_shown(it.kind)).collect();
        figures.sort_by_key(|it| self.names.place(&it.of));
        let are_actions = figures.iter().all(|it| it.kind == SampleKind::UserAction);
        let rows = figures.into_iter().filter_map(|figures| {
            let name = self.names.long(&figures.of, &written.within)?;
            let own = verdicts.iter().filter(|it| {
                SampleOf::Element(it.element) == figures.of && it.run.outcome == Outcome::Broken
            });
            let broke: Vec<Limit> = own.map(|it| it.limit).collect();
            Some(self.row(name, &figures.into(), &broke))
        });
        self.finished(
            &self.words.report.results.action,
            are_actions,
            rows.collect(),
        )
    }

    fn table_of_scenarios(&self, whole: Option<&Scenario>, named: &[&Scenario]) -> Option<Table> {
        let rows = whole.into_iter().chain(named.iter().copied());
        // Without user actions, the sum of a scenario is that of its requests.
        let is_action = |it: &ScenarioRow| it.kind == SampleKind::UserAction;
        let are_actions = rows.clone().all(|it| it.rows.iter().any(is_action));
        let rows = rows.filter_map(|it| {
            let name = it.name.as_deref().unwrap_or_else(|| self.all_of(&it.rows));
            Some(self.row(name.to_owned(), &it.all.as_ref()?.into(), &[]))
        });
        self.finished(&self.words.report.how.scenario, are_actions, rows.collect())
    }
}

fn limited(result: &AnalysisResult) -> BTreeSet<SampleOf> {
    let Some(judged) = &result.judged else {
        return BTreeSet::new();
    };
    let verdicts = judged.verdicts.verdicts.iter().map(|it| it.element);
    let limited = verdicts.chain(judged.verdicts.without_samples.iter().copied());
    let signs = judged.detected.incidents.iter().flat_map(|it| &it.signs);
    let signs = signs.filter(|it| matches!(it.measure, Measure::Limit(_)));
    let limited = limited.map(SampleOf::Element);
    limited.chain(signs.map(|it| it.of.clone())).collect()
}

/// Part of an ID, so it never changes.
fn word(signal: Signal) -> &'static str {
    match signal {
        Signal::Errors => "errors",
        Signal::Sla => "sla",
        Signal::Latency => "latency",
        Signal::Throughput => "throughput",
    }
}

/// The numbers of one row, as far as they are known.
struct Shown {
    samples: u64,
    failures: u64,
    average: Millis,
    p90: Option<Millis>,
    p95: Option<Millis>,
    p99: Option<Millis>,
}

impl From<&Totals> for Shown {
    fn from(totals: &Totals) -> Self {
        Self {
            samples: totals.samples,
            failures: totals.failures,
            average: totals.average,
            p90: Some(totals.p90),
            p95: Some(totals.p95),
            p99: Some(totals.p99),
        }
    }
}

impl From<&Figures> for Shown {
    fn from(figures: &Figures) -> Self {
        let of = |percent| {
            let mut all = figures.percentiles.iter();
            all.find(|(one, _)| one.percent() == percent)
                .map(|(_, time)| *time)
        };
        Self {
            samples: figures.samples,
            failures: figures.failures,
            average: Millis(u64::try_from(figures.average().as_millis()).unwrap_or(u64::MAX)),
            p90: of(Percentile::P90.percent()),
            p95: of(Percentile::P95.percent()),
            p99: of(99),
        }
    }
}

pub(crate) fn share(failures: u64, samples: u64) -> Ratio {
    let millionths = u128::from(failures) * 1_000_000 / u128::from(samples.max(1));
    let millionths = u32::try_from(millionths).unwrap_or(u32::MAX);
    // More failures than samples can't be.
    Ratio::new(millionths).unwrap_or_default()
}

/// How much slower or faster, in percent. `None` for anything but a response time.
fn change(difference: &Difference) -> Option<u128> {
    let (Measure::Percentile(_), Some(before), Some(now)) = (
        difference.measure,
        millis(difference.before),
        millis(difference.now),
    ) else {
        return None;
    };
    let percent = (now.abs_diff(before) * 100 + before / 2).checked_div(before)?;
    (percent > 0).then_some(percent)
}

fn millis(amount: Amount) -> Option<u128> {
    match amount {
        Amount::Time { millis } => Some(millis.0.into()),
        _ => None,
    }
}

/// A failure of JMeter itself is only called by its name. A code such as 200 is none, because a check
/// of the script failed.
fn named(code: &str, message: &str) -> Option<String> {
    if let Some(class) = code.strip_prefix("Non HTTP response code: ") {
        return class.rsplit('.').next().map(str::to_owned);
    }
    let is_good = code.len() == 3 && code.starts_with(['2', '3']);
    if code.is_empty() || is_good {
        return None;
    }
    Some(format!("{code} {message}").trim_end().to_owned())
}
