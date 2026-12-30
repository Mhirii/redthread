//! Which data would bring the team further.

use std::collections::BTreeMap;

use redthread_core::{
    AnalysisResult, Board, CampaignId, FileId, FileKind, KnownRun, ReadOutcome, ReadingState, Role,
    RunId, RunKind, TimeWindow, ToFetch, UserId, Viewer, to_fetch, visible_to,
};

use crate::{AuthContext, Result, Service};

/// Nobody has this ID, so a board for it holds nothing private.
const NOBODY: UserId = UserId(0);

/// What is worth getting.
#[derive(Debug)]
pub struct DataToFetch {
    /// For the person who asks, with what only they see.
    pub rows: Vec<ToFetch>,
    /// For anyone in the team, without a trace of private cards.
    pub for_others: Vec<ToFetch>,
    /// The names of the files with curves.
    pub files: BTreeMap<FileId, String>,
}

/// A row about a run without a time of its own takes that of the whole run.
fn rows(board: &Board, viewer: UserId, runs: &[KnownRun]) -> Vec<ToFetch> {
    let mut rows = to_fetch(&visible_to(board, Viewer::Team(viewer)), runs);
    for row in &mut rows {
        let run = runs.iter().find(|it| Some(it.run) == row.run);
        row.window = row.window.or(run.and_then(|it| it.window));
    }
    rows
}

impl Service {
    /// From the board as this person sees it. Only for editors.
    pub async fn to_fetch(
        &self,
        context: &AuthContext,
        campaign: CampaignId,
    ) -> Result<DataToFetch> {
        self.require_campaign_role(context, campaign, Role::Edit)
            .await?;
        let board = self.store.board(campaign).await?;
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
        let mut names = BTreeMap::new();
        for (row, _) in self.store.runs(campaign).await? {
            let files = self.store.files(row.id).await?;
            let curves = files.iter().filter(|it| it.kind == FileKind::Metrics);
            names.extend(curves.map(|it| (it.id, it.name.clone())));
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
        Ok(DataToFetch {
            rows: rows(&board, context.user(), &runs),
            for_others: rows(&board, NOBODY, &runs),
            files: names,
        })
    }
}
