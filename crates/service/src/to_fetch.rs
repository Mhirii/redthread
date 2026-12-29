//! Which data would bring the team further.

use redthread_core::{
    AnalysisResult, CampaignId, FileKind, KnownRun, ReadOutcome, ReadingState, Role, RunId,
    RunKind, TimeWindow, ToFetch, Viewer, to_fetch, visible_to,
};

use crate::{AuthContext, Result, Service};

impl Service {
    /// From the board as this person sees it. Only for editors.
    pub async fn to_fetch(
        &self,
        context: &AuthContext,
        campaign: CampaignId,
    ) -> Result<Vec<ToFetch>> {
        self.require_campaign_role(context, campaign, Role::Edit)
            .await?;
        let board = self.store.board(campaign).await?;
        let board = visible_to(&board, Viewer::Team(context.user()));
        let mut windows: Vec<(RunId, TimeWindow)> = Vec::new();
        for stored in self.store.stored_results(campaign).await? {
            let result = self.stored::<AnalysisResult>(&stored.result).await?;
            let Some(result) = result else {
                continue;
            };
            let ends = result.phases.first().zip(result.phases.last());
            let window = ends.and_then(|(first, last)| {
                let (start, end) = (first.phase.window.start(), last.phase.window.end());
                TimeWindow::new(start, end).ok()
            });
            windows.extend(window.map(|it| (stored.run, it)));
        }
        let mut runs = Vec::new();
        for (row, _) in self.store.runs(campaign).await? {
            let files = self.store.files(row.id).await?;
            let read = files
                .iter()
                .filter(|it| !it.left_out && it.reading == ReadingState::Read);
            let metrics = read.filter_map(|file| match &file.outcome {
                Some(ReadOutcome::Metrics(report)) => {
                    let time = TimeWindow::new(report.first?, report.last?).ok()?;
                    Some((file.id, time))
                }
                _ => None,
            });
            runs.push(KnownRun {
                run: row.id,
                window: windows.iter().find(|it| it.0 == row.id).map(|it| it.1),
                is_baseline: row.kind == Some(RunKind::Baseline),
                has_log: files.iter().any(|it| it.kind == FileKind::Log),
                metrics: metrics.collect(),
            });
        }
        Ok(to_fetch(&board, &runs))
    }
}
