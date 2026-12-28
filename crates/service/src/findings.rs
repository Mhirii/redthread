//! What the analysis found in the runs of a campaign, as far as its cards need it.

use redthread_core::{
    AnalysisResult, CampaignId, Cascades, Findings, GroupedBy, JudgedRun, Newness, Results,
    RunFigures, RunId, ScriptResults,
};
use redthread_storage::StoredResult;
use serde::de::DeserializeOwned;

use crate::{Result, Service, ServiceError};

impl Service {
    /// `None` when the run has no result, or one that is being worked out again.
    pub(crate) async fn newest_findings(
        &self,
        campaign: CampaignId,
        run: RunId,
    ) -> Result<Option<(Findings, i32)>> {
        let stored = self.store.stored_results(campaign).await?;
        let version = stored.iter().find(|it| it.run == run).map(|it| it.version);
        let Results { runs, judged } = self.results(&stored, |it| it == run).await?;
        let own = judged.into_iter().next();
        let findings = own.map(|own| Findings {
            run,
            phases: own.phases,
            incidents: own.incidents,
            skipped: own.skipped,
            runs,
        });
        Ok(findings.zip(version))
    }

    /// The figures of all of them, and what was found in those that are wanted. Whether any is new,
    /// the caller knows.
    pub(crate) async fn results(
        &self,
        stored: &[StoredResult],
        is_wanted: impl Fn(RunId) -> bool,
    ) -> Result<Results> {
        let mut results = Results::default();
        for stored in stored {
            // It is gone when a newer one just took its place.
            let Some(result) = self.stored::<AnalysisResult>(&stored.result).await? else {
                continue;
            };
            let mut elements = Vec::new();
            if result.grouped_by == GroupedBy::Script
                && let Some(key) = &stored.script
                && let Some(script) = self.stored::<ScriptResults>(key).await?
            {
                elements.extend(script.elements.into_iter().map(|it| it.element));
            }
            if is_wanted(stored.run)
                && stored.is_newest
                && let Some(judged) = result.judged
            {
                let cascades = match &stored.cascades {
                    Some(key) => self.stored::<Cascades>(key).await?,
                    None => None,
                };
                results.judged.push(JudgedRun {
                    run: stored.run,
                    newness: Newness::Known,
                    phases: result.phases.iter().map(|it| it.phase).collect(),
                    incidents: judged.detected.incidents,
                    skipped: cascades.map(|it| it.skipped).unwrap_or_default(),
                });
            }
            results.runs.push(RunFigures {
                run: stored.run,
                elements,
                figures: result.figures,
            });
        }
        Ok(results)
    }

    pub(crate) async fn stored<T: DeserializeOwned>(&self, key: &str) -> Result<Option<T>> {
        let objects = &self.files.objects;
        let Some(size) = objects.size(key).await? else {
            return Ok(None);
        };
        let text = objects.read(key, 0..size).await?;
        // Never with the reason, which can quote a name.
        let found = serde_json::from_slice(&text);
        found.map_err(|_| ServiceError::Internal("a stored result can't be read"))
    }
}
