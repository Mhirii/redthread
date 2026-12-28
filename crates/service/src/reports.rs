//! The report of a campaign as a file.

use std::collections::BTreeSet;

use jiff::tz::TimeZone;
use opentelemetry::{KeyValue, global};
use redthread_analysis::CALCULATION;
use redthread_core::{AnalysisResult, CampaignId, ReportVersion, Role};
use redthread_report::{Facts, ReportRun, Sight, Words, markdown, what_matters, write};
use tracing::{Instrument, info_span};

use crate::campaigns::Campaign;
use crate::{AuthContext, Result, Service, ServiceError};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ReportRuns {
    Every,
    /// Those over a limit, those with a finding, and the baseline.
    WhatMatters,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReportFile {
    pub name: String,
    pub text: String,
}

/// What someone should know before a file goes out.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Unexplained {
    /// Confirmed causes that the client can't see.
    pub causes: usize,
    /// Broken limits that only the file for us explains.
    pub limits: usize,
    /// Runs with files but without current results. They are in neither file.
    pub waiting: usize,
}

struct Measured {
    runs: Vec<ReportRun>,
    waiting: usize,
}

impl Service {
    /// As one Markdown file, with times in this time zone.
    pub async fn report_file(
        &self,
        context: &AuthContext,
        campaign: CampaignId,
        version: ReportVersion,
        runs: ReportRuns,
        timezone: &str,
        words: &Words,
    ) -> Result<ReportFile> {
        let found = self.reported_campaign(context, campaign).await?;
        let zone = TimeZone::get(timezone).map_err(|_| ServiceError::UnknownTimezone)?;
        let project = self
            .require_project_role(context, found.project, Role::Edit)
            .await?;
        let measured = self.measured(campaign);
        let measured = measured.instrument(info_span!("fetch results")).await?;
        let board = self.store.board(campaign).await?;
        let text = info_span!("write report").in_scope(|| {
            let sight = Sight::new(&board, version);
            let runs = match runs {
                ReportRuns::Every => measured.runs,
                ReportRuns::WhatMatters => what_matters(&measured.runs, &sight),
            };
            // Until a person confirms them, limits count as not set.
            let limits = found.sla.as_ref().filter(|it| it.confirmed);
            let facts = Facts {
                project: &project.name,
                campaign: &found.name,
                sight: &sight,
                runs: &runs,
                limits: limits.map(|it| &it.rules),
                calculation: CALCULATION,
                zone: &zone,
            };
            let report = write(&facts, words);
            markdown(&report, version == ReportVersion::Internal, words)
        });
        let kind = match version {
            ReportVersion::Internal => "internal",
            ReportVersion::Client => "client",
        };
        global::meter("redthread")
            .u64_counter("redthread.reports.written")
            .build()
            .add(1, &[KeyValue::new("version", kind)]);
        let (user, bytes) = (context.user(), text.len());
        tracing::info!(%user, %campaign, version = kind, bytes, "a report was written");
        Ok(ReportFile {
            name: format!("{}.md", found.name),
            text,
        })
    }

    /// What the file for the client leaves without a reason. Private cards aren't counted.
    pub async fn unexplained(
        &self,
        context: &AuthContext,
        campaign: CampaignId,
    ) -> Result<Unexplained> {
        self.reported_campaign(context, campaign).await?;
        let measured = self.measured(campaign);
        let measured = measured.instrument(info_span!("fetch results")).await?;
        let board = self.store.board(campaign).await?;
        let counted = redthread_report::Unexplained::new(&board, &measured.runs);
        Ok(Unexplained {
            causes: counted.causes,
            limits: counted.limits,
            waiting: measured.waiting,
        })
    }

    /// For a viewer there is no report, as if there were no campaign.
    async fn reported_campaign(
        &self,
        context: &AuthContext,
        campaign: CampaignId,
    ) -> Result<Campaign> {
        let found = self.require_campaign_role(context, campaign, Role::Edit);
        found.await.map_err(|error| match error {
            ServiceError::Forbidden => ServiceError::NotFound,
            other => other,
        })
    }

    async fn measured(&self, campaign: CampaignId) -> Result<Measured> {
        let known = self.store.runs(campaign).await?;
        let mut runs: Vec<ReportRun> = Vec::new();
        for stored in self.store.stored_results(campaign).await? {
            let run = known.iter().find(|(run, _)| run.id == stored.run);
            // It is gone when a newer one just took its place.
            if let Some((run, _)) = run
                && stored.is_newest
                && let Some(result) = self.stored::<AnalysisResult>(&stored.result).await?
            {
                runs.push(ReportRun {
                    id: run.id,
                    name: run.name.clone(),
                    number: run.number,
                    kind: run.kind,
                    result,
                });
            }
        }
        let done: BTreeSet<_> = runs.iter().map(|it| it.id).collect();
        let waiting = known.iter().filter(|(run, files)| {
            let has_files = files.working + files.read + files.stopped > 0;
            has_files && !done.contains(&run.id)
        });
        Ok(Measured {
            waiting: waiting.count(),
            runs,
        })
    }
}
