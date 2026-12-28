//! Everything that is shown about a run, put together.

use redthread_core::{
    Amount, AnalysisResult, Cascades, ElementId, Figures, GroupedBy, Judged, Limit, MainAction,
    MeasuredPhase, Outcome, Percentile, SampleKind, SampleOf, SlaVerdict, SlaVerdicts, Slas,
    TimePoint, Timestamp,
};
use redthread_script::Script;

use crate::run::{BUCKET, down_to_bucket};
use crate::{DefaultMethod, Error, Method, Run};

/// The version of our calculation. It grows with every change that can give other rows or another
/// result for the same files.
pub const CALCULATION: i32 = 2;

const PERCENTILES: [Percentile; 2] = [Percentile::P90, Percentile::P95];

impl Run {
    /// `grouped_by` says whether `script` is the one of the run, or an empty one. Without limits,
    /// it stops after the figures.
    pub async fn result(
        &self,
        script: &Script,
        grouped_by: GroupedBy,
        cascades: &Cascades,
        slas: Option<&Slas>,
    ) -> Result<AnalysisResult, Error> {
        let found = self.phases(script).await?;
        let mut phases = Vec::new();
        for &phase in &found.phases {
            let figures = DefaultMethod.figures(self, phase.window, &PERCENTILES);
            phases.push(MeasuredPhase {
                phase,
                figures: figures.await?,
            });
        }
        let figures = match self.span() {
            Some(span) => DefaultMethod.figures(self, span, &PERCENTILES).await?,
            None => Vec::new(),
        };
        let judged = match slas {
            Some(slas) => {
                let phases = &found.phases;
                let verdicts = self.verdicts(script, slas, &DefaultMethod, phases).await?;
                let detected = self.incidents(script, slas, phases, cascades, &verdicts);
                Some(Judged {
                    detected: detected.await?,
                    verdicts,
                })
            }
            None => None,
        };
        let worst = judged.as_ref().and_then(|one| worst(&one.verdicts));
        let worst = worst.map(SampleOf::Element);
        let worst = figures.iter().find(|one| Some(&one.of) == worst.as_ref());
        let main = match worst.or_else(|| main_action(&figures)) {
            Some(main) => Some(self.main(main).await?),
            None => None,
        };
        Ok(AnalysisResult {
            grouped_by,
            source: found.source,
            phases,
            figures,
            main,
            judged,
        })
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

/// What breaks its limit for the whole run most, if anything does.
fn worst(verdicts: &SlaVerdicts) -> Option<ElementId> {
    let verdicts = verdicts.verdicts.iter();
    let broken = verdicts.filter(|one| one.run.outcome == Outcome::Broken);
    // The first of several, so that it is the same one every time.
    let worst = broken.rev().max_by_key(|one| times_over(one));
    worst.map(|one| one.element)
}

/// How many times its limit it is, in thousandths, so that times and error rates compare.
fn times_over(verdict: &SlaVerdict) -> u64 {
    let (measured, limit) = match (verdict.run.measured, verdict.limit) {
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
