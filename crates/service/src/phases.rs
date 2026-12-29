//! Edges between the phases of a run that a person moves.

use redthread_core::{AnalysisResult, MovedEdges, RunId, Timestamp};

use crate::{AuthContext, Result, RunAnalysis, Service, ServiceError};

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
        tracing::info!(%user, %run, "phases were moved");
        Ok(())
    }

    /// The same for an agent, which never replaces edges that were moved. False when they were.
    pub async fn move_phases_once(
        &self,
        context: &AuthContext,
        run: RunId,
        edges: Vec<Timestamp>,
    ) -> Result<bool> {
        let RunAnalysis { result, .. } = self.analysis(context, run).await?;
        if self.store.has_moved_edges(run).await? {
            return Ok(false);
        }
        let result: Option<AnalysisResult> = result
            .map(serde_json::from_value)
            .transpose()
            .map_err(|_| ServiceError::Internal("a stored result has an unknown shape"))?;
        let guess = result.ok_or(ServiceError::PhasesChanged)?.guess;
        let moved = MovedEdges { edges, guess };
        self.move_phases(context, run, &moved).await?;
        Ok(true)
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
