//! Everything that is shown about a run, put together.

use redthread_core::{
    AnalysisResult, Figures, GroupedBy, MainAction, MeasuredPhase, Percentile, SampleKind,
    TimePoint, Timestamp,
};
use redthread_script::Script;

use crate::run::{BUCKET, down_to_bucket};
use crate::{DefaultMethod, Error, Method, Run};

/// The version of our calculation. It grows with every change that can give other rows or another
/// result for the same files.
pub const CALCULATION: i32 = 1;

const PERCENTILES: [Percentile; 2] = [Percentile::P90, Percentile::P95];

impl Run {
    /// `grouped_by` says whether `script` is the one of the run, or an empty one.
    pub async fn result(
        &self,
        script: &Script,
        grouped_by: GroupedBy,
    ) -> Result<AnalysisResult, Error> {
        let found = self.phases(script).await?;
        let mut phases = Vec::new();
        for phase in found.phases {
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
        let main = match main_action(&figures) {
            Some(main) => Some(self.main(main).await?),
            None => None,
        };
        Ok(AnalysisResult {
            grouped_by,
            source: found.source,
            phases,
            figures,
            main,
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
