//! What stands out in a run without anyone asking. Silence is the default.

use redthread_core::{Clue, MeasuredPhase, TimeWindow};

use crate::{Error, Run};

impl Run {
    pub(crate) async fn clues(
        &self,
        phases: &[MeasuredPhase],
        left_out: &[TimeWindow],
    ) -> Result<Vec<Clue>, Error> {
        let limit = self.hidden_limit(phases, left_out).await?;
        Ok(limit.into_iter().collect())
    }
}
