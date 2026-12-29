//! What the analysis found in the runs of a campaign, as far as its cards need it.

use redthread_core::{
    AnalysisResult, Beside, CampaignId, Cascades, Findings, GroupedBy, JudgedRun, Metric, Newness,
    Results, RunFigures, RunId, ScriptResults, TimeWindow,
};
use redthread_storage::StoredResult;
use serde::de::DeserializeOwned;

use crate::metrics::{MOST_POINTS, has_curves};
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
            beside: own.beside,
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
                let users = result.main.iter().flat_map(|it| &it.points);
                let users = users.filter_map(|it| Some((it.at, it.users?)));
                let (first, last) = (result.phases.first(), result.phases.last());
                let window = first.zip(last).and_then(|(first, last)| {
                    let (start, end) = (first.phase.window.start(), last.phase.window.end());
                    TimeWindow::new(start, end).ok()
                });
                let metrics = match window {
                    Some(window) if !judged.detected.incidents.is_empty() => {
                        self.metrics_beside(stored.run, window).await?
                    }
                    _ => Vec::new(),
                };
                let beside = Beside {
                    metrics,
                    users: users.collect(),
                    clues: result.clues,
                };
                results.judged.push(JudgedRun {
                    run: stored.run,
                    newness: Newness::Known,
                    phases: result.phases.iter().map(|it| it.phase).collect(),
                    incidents: judged.detected.incidents,
                    skipped: cascades.map(|it| it.skipped).unwrap_or_default(),
                    beside,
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

    /// Whoever calls this has checked who is asking. The board does without a file that can't be
    /// read in time.
    async fn metrics_beside(&self, run: RunId, window: TimeWindow) -> Result<Vec<Metric>> {
        let mut metrics = Vec::new();
        for file in self.store.files(run).await?.into_iter().filter(has_curves) {
            let id = file.id;
            match self.read_curves(file, window, MOST_POINTS).await {
                Ok(curves) => metrics.extend(curves.into_iter().map(|it| Metric {
                    name: it.name,
                    points: it.points,
                })),
                Err(error) => tracing::warn!(%run, file = %id, %error, "metrics were left out"),
            }
        }
        Ok(metrics)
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
