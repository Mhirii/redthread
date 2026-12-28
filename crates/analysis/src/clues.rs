//! What stands out in a run without anyone asking. Silence is the default.

use redthread_core::{Clue, Judged, MeasuredPhase, TimeWindow};

use crate::{Error, Run};

impl Run {
    pub(crate) async fn clues(
        &self,
        phases: &[MeasuredPhase],
        left_out: &[TimeWindow],
        judged: Option<&Judged>,
    ) -> Result<Vec<Clue>, Error> {
        let limit = self.hidden_limit(phases, left_out).await?;
        let mut clues: Vec<Clue> = limit.into_iter().collect();
        clues.extend(self.shares(phases, left_out, judged).await?);
        Ok(clues)
    }
}
