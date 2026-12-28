//! Edges between the phases of a run that a person moves.

use redthread_core::{MovedEdges, RunId};

use crate::{AuthContext, Result, Service, ServiceError};

impl Service {
    /// Keeps them, and asks for the analysis again. Until it is done, the last result stays.
    pub async fn move_phases(
        &self,
        context: &AuthContext,
        run: RunId,
        moved: &MovedEdges,
    ) -> Result<()> {
        self.require_run_role(context, run).await?;
        // The guess comes with the request. Whether it is still the one of the run is checked where
        // the edges are stored.
        moved.on(&moved.guess)?;
        let user = context.user();
        if !self.store.move_edges(run, moved, user).await? {
            return Err(ServiceError::PhasesChanged);
        }
        tracing::info!(%user, %run, "phases were moved by a person");
        Ok(())
    }

    /// Goes back to the guessed phases.
    pub async fn reset_phases(&self, context: &AuthContext, run: RunId) -> Result<()> {
        self.require_run_role(context, run).await?;
        if self.store.forget_edges(run).await? {
            tracing::info!(user = %context.user(), %run, "phases are guessed again");
        }
        Ok(())
    }
}
