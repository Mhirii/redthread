//! How the same test of a project went from one run to the next.

use redthread_analysis::{PastRun, releases};
use redthread_core::{ProjectId, Releases};
use tracing::{Instrument, info_span};

use crate::analyzing::Reference;
use crate::{AuthContext, Result, Service};

/// The newest runs of a project that are looked at.
const RUNS: i64 = 60;

impl Service {
    /// From what is stored of each run. For someone who can't edit, there is nothing.
    pub async fn releases(&self, context: &AuthContext, project: ProjectId) -> Result<Releases> {
        self.hide_unless_editor(context, project).await?;
        let span = info_span!("releases", %project);
        let rows = self.store.past_runs(project, RUNS).instrument(span).await?;
        let all = rows.len();
        let runs = rows.into_iter().filter_map(|row| {
            // An older version of ours may have written it otherwise. The run is analyzed again.
            let Reference { scripts, summary } = serde_json::from_value(row.summary?).ok()?;
            Some(PastRun {
                id: row.id,
                campaign: row.campaign,
                campaign_name: row.campaign_name,
                number: row.number,
                name: row.name,
                scripts,
                summary,
            })
        });
        let mut runs: Vec<PastRun> = runs.collect();
        runs.sort_by_key(|run| (run.campaign, run.number));
        Ok(Releases {
            left_out: all - runs.len(),
            tests: releases(&runs),
        })
    }
}
