//! What stands out in a run without anyone asking. Silence is the default.

use redthread_core::{Cascades, Clue, Judged, MeasuredPhase, PhaseKind, SampleKind, TimeWindow};
use redthread_script::Script;

use crate::drift::Drift;
use crate::failing;
use crate::left_out::is_left_out;
use crate::rhythm::Rhythm;
use crate::series::{Bucket, Grid};
use crate::shares::Recorded;
use crate::{Error, Run};

impl Run {
    pub(crate) async fn clues(
        &self,
        script: &Script,
        cascades: &Cascades,
        phases: &[MeasuredPhase],
        left_out: &[TimeWindow],
        judged: Option<&Judged>,
        recorded: Option<&Recorded>,
    ) -> Result<Vec<Clue>, Error> {
        let limit = self.hidden_limit(phases, left_out).await?;
        let mut clues: Vec<Clue> = limit.into_iter().collect();
        clues.extend(self.shares(phases, left_out, judged, recorded).await?);
        clues.extend(
            self.over_time_of_level(script, cascades, phases, left_out)
                .await?,
        );
        Ok(clues)
    }

    /// What repeats or grows on the longest level.
    async fn over_time_of_level(
        &self,
        script: &Script,
        cascades: &Cascades,
        phases: &[MeasuredPhase],
        left_out: &[TimeWindow],
    ) -> Result<Vec<Clue>, Error> {
        let (Some(span), Some(level)) = (self.span(), longest_level(phases)) else {
            return Ok(Vec::new());
        };
        let all: Vec<_> = phases.iter().map(|one| one.phase).collect();
        let grid = Grid::new(span, &all);
        let on_level = (0..grid.buckets).filter(|&at| grid.phases[at] == Some(level));
        let on_level: Vec<usize> = on_level.collect();
        let Some(&first) = on_level.first() else {
            return Ok(Vec::new());
        };
        let start = grid.at(first);
        let counts = |at: &usize| !is_left_out(left_out, grid.at(*at));
        let level = phases[level].phase.window;
        let mut kept = on_level.iter().filter(|at| counts(at));
        let kept = (kept.next(), kept.next_back());
        let (Some(&from), Some(&to)) = kept else {
            return Ok(Vec::new());
        };
        let window = TimeWindow::new(
            grid.at(from).max(level.start()),
            grid.at(to + 1).min(level.end()),
        );
        let mut rhythm = Rhythm::new(start, on_level.iter().map(counts));
        let mut drift = Drift::new(window.unwrap_or(level));
        let each = self.each_whole_series(&grid, |series| {
            if series.kind == SampleKind::UserAction {
                return;
            }
            let buckets = on_level.iter();
            let buckets = buckets.map(|at| counts(at).then(|| &series.buckets[*at]));
            let buckets: Vec<Option<&Bucket>> = buckets.collect();
            rhythm.add(&buckets);
            let kept: Vec<&Bucket> = buckets.into_iter().flatten().collect();
            drift.add(&series.of, &kept);
        });
        each.await?;
        let codes = self.codes(&grid, script, cascades).await?;
        let counted: Vec<usize> = on_level.iter().copied().filter(|at| counts(at)).collect();
        let failing = failing::clue(&codes, &grid, &counted);
        let clues = failing.into_iter().chain(rhythm.clue());
        Ok(clues.chain(drift.clue()).collect())
    }
}

/// The position of the first one, when several are as long.
pub(crate) fn longest_level(phases: &[MeasuredPhase]) -> Option<usize> {
    let is_level =
        |one: &MeasuredPhase| matches!(one.phase.kind, PhaseKind::Step | PhaseKind::Steady);
    let length = |at: &usize| {
        let window = phases[*at].phase.window;
        window.end().as_millis() - window.start().as_millis()
    };
    let levels = (0..phases.len()).filter(|at| is_level(&phases[*at]));
    levels.rev().max_by_key(length)
}
