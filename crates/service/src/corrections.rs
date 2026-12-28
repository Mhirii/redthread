//! What a person says about the script of a run, where the app only guessed or found nothing. A
//! token is refused.

use redthread_core::{DependencyId, ElementId, RunId};

use crate::{AuthContext, Result, Service, ServiceError};

/// As long as a label can be in the script results.
const LONGEST_LABEL: usize = 1_000;

impl Service {
    /// Says which element a label belongs to. `None` takes that back.
    pub async fn choose_label(
        &self,
        context: &AuthContext,
        run: RunId,
        label: &str,
        element: Option<ElementId>,
    ) -> Result<()> {
        context.session()?;
        self.require_run_role(context, run).await?;
        // Postgres can't store a zero byte.
        if label.len() > LONGEST_LABEL || label.contains('\0') {
            return Err(ServiceError::BadLabel);
        }
        let user = context.user();
        self.store.choose_label(run, label, element, user).await?;
        tracing::info!(%user, %run, "a label was matched by a person");
        Ok(())
    }

    /// Says whether a dependency is real. `None` takes that back.
    pub async fn answer_dependency(
        &self,
        context: &AuthContext,
        run: RunId,
        dependency: DependencyId,
        holds: Option<bool>,
    ) -> Result<()> {
        context.session()?;
        self.require_run_role(context, run).await?;
        let user = context.user();
        self.store
            .answer_dependency(run, dependency, holds, user)
            .await?;
        tracing::info!(%user, %run, "a dependency was answered by a person");
        Ok(())
    }
}
