//! Everything that is shown about a run, put together.

use std::collections::{HashMap, HashSet};

use redthread_core::{
    Amount, AnalysisResult, Attributed, Cascades, Cause, Edges, ElementId, Figures, GroupedBy,
    Judged, Limit, LimitCheck, MainAction, MeasuredPhase, MovedEdges, NamedElement, Outcome,
    Percentile, SampleKind, SampleOf, ScriptElement, SlaVerdicts, Slas, TimePoint, TimeWindow,
    Timestamp,
};
use redthread_script::Script;

use crate::capacity::capacity;
use crate::codes::passes_without;
use crate::left_out::{is_left_out, left_out};
use crate::run::{BUCKET, down_to_bucket, up_to_bucket};
use crate::slas::inside_actions;
use crate::{DefaultMethod, Error, Method, Run};

/// The version of our calculation. It grows with every change that can give other rows or another
/// result for the same files.
pub const CALCULATION: i32 = 19;

const PERCENTILES: [Percentile; 2] = [Percentile::P90, Percentile::P95];

impl Run {
    /// `grouped_by` says whether `script` is the one of the run, or an empty one. Without limits,
    /// it stops after the figures. Everything goes by the edges that a person moved, when they fit
    /// the guess. The comparison with the baseline is left to the caller. Only the figures and the
    /// verdicts go without the time in `windows`.
    pub async fn result(
        &self,
        script: &Script,
        grouped_by: GroupedBy,
        cascades: &Cascades,
        slas: Option<&Slas>,
        edges: Option<&MovedEdges>,
        windows: &[TimeWindow],
    ) -> Result<AnalysisResult, Error> {
        let (guess, moved) = self.phases_with(script, edges).await?;
        let edges = if moved.is_some() {
            Edges::Moved
        } else {
            Edges::Guessed
        };
        let phases = moved.unwrap_or_else(|| guess.phases.clone());
        let left_out = left_out(windows, &phases);
        let from_outside = from_outside(script, cascades);
        let mut measured = Vec::new();
        for &phase in &phases {
            let figures = self.all_figures(phase.window, &left_out, &from_outside);
            let figures = figures.await?;
            measured.push(MeasuredPhase { phase, figures });
        }
        let figures = match self.span() {
            Some(span) => self.all_figures(span, &left_out, &from_outside).await?,
            None => Vec::new(),
        };
        // What only ran in the time that is left out still needs its name.
        let everything = match self.span() {
            Some(span) if !left_out.is_empty() => {
                Some(self.all_figures(span, &[], &from_outside).await?)
            }
            _ => None,
        };
        let everything = everything.as_ref().unwrap_or(&figures);
        let judged = match slas {
            Some(slas) => {
                let method = &DefaultMethod;
                let verdicts = self.verdicts(script, slas, method, &phases, &left_out);
                let verdicts = verdicts.await?;
                let of_everything = if left_out.is_empty() {
                    None
                } else {
                    Some(self.verdicts(script, slas, method, &phases, &[]).await?)
                };
                let of_everything = of_everything.as_ref().unwrap_or(&verdicts);
                let detected = self.incidents(script, slas, &phases, cascades, of_everything);
                Some(Judged {
                    detected: detected.await?,
                    verdicts,
                    against: None,
                })
            }
            None => None,
        };
        let verdicts = judged.as_ref().map(|one| &one.verdicts);
        let scenarios = self
            .scenarios(script, grouped_by, verdicts, &left_out)
            .await?;
        let worst = judged.as_ref().and_then(|one| worst(&one.verdicts));
        let worst = worst.map(SampleOf::Element);
        let worst = figures.iter().find(|one| Some(&one.of) == worst.as_ref());
        let main = match worst.or_else(|| main_action(&figures).or_else(|| main_action(everything)))
        {
            Some(main) => Some(self.main(main).await?),
            None => None,
        };
        let own = self.own_failures().await?;
        let own_failures: u64 = own.values().sum();
        let own_failures_decide = match verdicts {
            Some(verdicts) => passes_without(&own, verdicts, script),
            None => {
                let requests = figures
                    .iter()
                    .filter(|it| it.kind != SampleKind::UserAction);
                let failures: u64 = requests.map(|it| it.failures).sum();
                own_failures > 0 && own_failures * 2 >= failures
            }
        };
        let recorded = self.recorded().await?;
        let clues = self
            .clues(
                script,
                cascades,
                &measured,
                &left_out,
                judged.as_ref(),
                recorded.as_ref(),
            )
            .await?;
        let mut result = AnalysisResult {
            grouped_by,
            source: guess.source,
            elements: elements(script, everything, judged.as_ref()),
            phases: measured,
            edges,
            guess: guess.phases,
            time_split: self.time_split(&left_out).await?,
            load: self.load(script).await?,
            left_out,
            figures,
            own_failures,
            own_failures_decide,
            main,
            judged,
            scenarios,
            clues,
            recorded: recorded.filter(|one| one.is_place).map(|one| one.column),
            capacity: None,
        };
        result.capacity = capacity(&result, guess.is_held);
        Ok(result)
    }

    /// With the failures that go back to another one.
    async fn all_figures(
        &self,
        part: TimeWindow,
        left_out: &[TimeWindow],
        from_outside: &[Attributed],
    ) -> Result<Vec<Figures>, Error> {
        let mut figures = DefaultMethod
            .figures(self, part, left_out, &PERCENTILES)
            .await?;
        // The same buckets as those of the figures.
        let start = down_to_bucket(part.start().as_millis());
        let end = up_to_bucket(part.end().as_millis());
        let mut consequences: HashMap<ElementId, u64> = HashMap::new();
        for one in from_outside {
            let is_inside = (start..end).contains(&one.at.as_millis());
            if is_inside && !is_left_out(left_out, one.at) {
                *consequences.entry(one.element).or_default() += one.failures;
            }
        }
        for one in &mut figures {
            if let SampleOf::Element(element) = &one.of {
                one.consequences = consequences.get(element).copied().unwrap_or(0);
            }
        }
        Ok(figures)
    }

    async fn main(&self, main: &Figures) -> Result<MainAction, Error> {
        let users = self.threads(None).await?;
        let p90 = self.over_time(&main.of, main.kind, Percentile::P90).await?;
        let mut points = Vec::new();
        if let Some(span) = self.span() {
            let first = down_to_bucket(span.start().as_millis());
            for at in (first..=span.end().as_millis()).step_by(BUCKET as usize) {
                let at = Timestamp::from_millis(at);
                points.push(TimePoint {
                    at,
                    users: users.get(&at).copied(),
                    p90: p90.get(&at).copied(),
                });
            }
        }
        Ok(MainAction {
            of: main.of.clone(),
            kind: main.kind,
            points,
        })
    }
}

/// Without the failures of a user action that go back to a request in it.
fn from_outside(script: &Script, cascades: &Cascades) -> Vec<Attributed> {
    let mut known: HashMap<(ElementId, ElementId), bool> = HashMap::new();
    let mut is_from_outside = |one: &Attributed| match one.cause {
        Cause::Request(request) => *known
            .entry((request, one.element))
            .or_insert_with(|| !script.is_inside(request, one.element)),
        Cause::Outage(_) => true,
    };
    let attributed = cascades.attributed.iter();
    let attributed = attributed.filter(|one| is_from_outside(one));
    attributed.cloned().collect()
}

/// Everything that has figures or limits, in the order of the script.
fn elements(script: &Script, figures: &[Figures], judged: Option<&Judged>) -> Vec<NamedElement> {
    let mut wanted: HashSet<ElementId> = HashSet::new();
    for one in figures {
        if let SampleOf::Element(element) = &one.of {
            wanted.insert(*element);
        }
    }
    if let Some(judged) = judged {
        wanted.extend(&judged.verdicts.without_samples);
    }
    let all = script.elements.iter();
    let by_id: HashMap<ElementId, &ScriptElement> = all.map(|one| (one.id, one)).collect();
    let inside = inside_actions(script);
    let wanted = script
        .elements
        .iter()
        .filter(|one| wanted.contains(&one.id));
    wanted
        .map(|one| {
            let around = |one: &&ScriptElement| by_id.get(&one.parent?).copied();
            let up = std::iter::successors(Some(one), around);
            let mut names: Vec<String> = up.map(|one| one.name.clone()).collect();
            names.reverse();
            NamedElement {
                id: one.id,
                names,
                is_transaction: !inside.contains(&one.id),
            }
        })
        .collect()
}

/// What breaks its limit for the whole run most, if anything does.
fn worst(verdicts: &SlaVerdicts) -> Option<ElementId> {
    let verdicts = verdicts.verdicts.iter();
    let broken = verdicts.filter(|one| one.run.outcome == Outcome::Broken);
    // The first of several, so that it is the same one every time.
    let worst = broken
        .rev()
        .max_by_key(|one| times_over(one.limit, &one.run));
    worst.map(|one| one.element)
}

/// How many times its limit it is, in thousandths, so that times and error rates compare.
pub(crate) fn times_over(limit: Limit, check: &LimitCheck) -> u64 {
    let (measured, limit) = match (check.measured, limit) {
        (Amount::Time { millis }, Limit::Average(limit) | Limit::Percentile(_, limit)) => {
            (millis.0, limit.0)
        }
        (Amount::Share { ratio }, Limit::ErrorRate(limit)) => {
            (ratio.millionths().into(), limit.millionths().into())
        }
        _ => return 0,
    };
    measured.saturating_mul(1_000) / limit.max(1)
}

/// The user action with the most samples. Without user actions, anything counts.
fn main_action(figures: &[Figures]) -> Option<&Figures> {
    let most = |actions: bool| {
        let fitting = figures
            .iter()
            .filter(move |one| !actions || one.kind == SampleKind::UserAction);
        // The first of several, so that it is the same one every time.
        fitting.rev().max_by_key(|one| one.samples)
    };
    most(true).or_else(|| most(false))
}
