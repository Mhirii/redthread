//! What the script of a run says, and what someone answers where its code doesn't say it.

use std::collections::BTreeSet;

use redthread_core::{ProjectId, RunId, ScriptResults};

use crate::{AuthContext, Result, Service, ServiceError};

/// Of one answer.
const MOST_NAMES: usize = 100;
const LONGEST_NAME: usize = 200;

/// What a script does with variables.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ScriptAnswer {
    pub reads: Vec<String>,
    pub sets: Vec<String>,
}

impl Service {
    /// The last script results of a run, also while newer ones are worked out. `None` without any.
    pub async fn script_model(
        &self,
        context: &AuthContext,
        run: RunId,
    ) -> Result<Option<ScriptResults>> {
        self.require_run_role(context, run).await?;
        self.stored_script(run).await
    }

    /// Says what a script reads and sets. The answer holds for every run of the project that has
    /// the same script, and those are matched again. Gives how many.
    pub async fn resolve_script_gap(
        &self,
        context: &AuthContext,
        run: RunId,
        content_hash: &str,
        answer: &ScriptAnswer,
    ) -> Result<usize> {
        let project = self.require_run_role(context, run).await?;
        let names = || answer.reads.iter().chain(&answer.sets);
        let is_name = |name: &String| {
            !name.trim().is_empty() && name.len() <= LONGEST_NAME && !name.contains('\0')
        };
        if names().count() > MOST_NAMES || !names().all(is_name) {
            return Err(ServiceError::BadLabel);
        }
        let runs = self.runs_with_gap(project, run, content_hash).await?;
        // One that was answered before is no gap any more, and can still be answered better.
        if runs.is_empty() && !self.store.has_script_answer(project, content_hash).await? {
            return Err(ServiceError::NotFound);
        }
        let runs = if runs.is_empty() { vec![run] } else { runs };
        let user = context.user();
        let names = (answer.reads.as_slice(), answer.sets.as_slice());
        self.store
            .answer_script(project, content_hash, names, user, &runs)
            .await?;
        tracing::info!(%user, %project, %run, runs = runs.len(), "a script gap was answered");
        Ok(runs.len())
    }

    async fn runs_with_gap(
        &self,
        project: ProjectId,
        run: RunId,
        content_hash: &str,
    ) -> Result<Vec<RunId>> {
        let mut all = BTreeSet::from([run]);
        for campaign in self.store.campaigns(project).await? {
            let runs = self.store.runs(campaign.id).await?;
            all.extend(runs.into_iter().map(|(run, _)| run.id));
        }
        let mut found = Vec::new();
        for run in all {
            let script = self.stored_script(run).await?;
            if script.is_some_and(|it| it.gaps.iter().any(|gap| gap.content_hash == content_hash)) {
                found.push(run);
            }
        }
        Ok(found)
    }

    async fn stored_script(&self, run: RunId) -> Result<Option<ScriptResults>> {
        let state = self.store.script_state(run).await?;
        match state.and_then(|state| state.object_key) {
            Some(key) => self.stored(&key).await,
            None => Ok(None),
        }
    }
}
