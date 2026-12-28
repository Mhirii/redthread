//! What the analysis found in a run, as far as its cards need it.

use redthread_core::{
    AnalysisResult, CampaignId, Cascades, Findings, GroupedBy, RunFigures, RunId, ScriptResults,
};
use serde::de::DeserializeOwned;

use crate::{Result, Service, ServiceError};

impl Service {
    /// `None` when the run has no result, or one that is being worked out again.
    pub(crate) async fn newest_findings(
        &self,
        campaign: CampaignId,
        run: RunId,
    ) -> Result<Option<Findings>> {
        let mut runs = Vec::new();
        let mut own = None;
        for stored in self.store.stored_results(campaign).await? {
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
            if stored.run == run
                && stored.is_newest
                && let Some(judged) = result.judged
            {
                let cascades = match &stored.cascades {
                    Some(key) => self.stored::<Cascades>(key).await?,
                    None => None,
                };
                let phases = result.phases.iter().map(|it| it.phase).collect();
                own = Some((phases, judged.detected.incidents, cascades));
            }
            runs.push(RunFigures {
                run: stored.run,
                elements,
                figures: result.figures,
            });
        }
        Ok(own.map(|(phases, incidents, cascades)| Findings {
            run,
            phases,
            incidents,
            skipped: cascades.map(|it| it.skipped).unwrap_or_default(),
            runs,
        }))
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
