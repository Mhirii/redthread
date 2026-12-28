//! The report of a campaign: its paragraphs on the board, and the file.

use std::collections::{BTreeMap, BTreeSet};

use jiff::tz::TimeZone;
use opentelemetry::{KeyValue, global};
use redthread_analysis::CALCULATION;
use redthread_core::{
    Action, Actor, AnalysisResult, Batch, BatchId, CampaignId, ReportVersion, Role, change,
};
use redthread_report::{Facts, ReportRun, Sight, Words, markdown, updates, what_matters, write};
use redthread_storage::{RunFiles, RunRow, StoredResult};
use tracing::{Instrument, info_span};

use crate::board::now;
use crate::campaigns::Campaign;
use crate::{AuthContext, Result, Service, ServiceError};

/// Who the paragraphs are by.
const ALGORITHM: &str = "report";
const VERSION: &str = "1";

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
    /// Writes one version of the report on the board, or brings it up to date, and answers with the
    /// board's position. What a person edited stays, and so does a sentence that still says the
    /// same. It is one step for undo, of the person who asked. Without a difference it changes
    /// nothing. The first time, `timezone` becomes that of the report. A token is refused.
    pub async fn write_report(
        &self,
        context: &AuthContext,
        campaign: CampaignId,
        batch: BatchId,
        version: ReportVersion,
        timezone: &str,
        words: &Words,
    ) -> Result<u64> {
        context.session()?;
        let found = self.reported_campaign(context, campaign).await?;
        let project = self
            .require_project_role(context, found.project, Role::Edit)
            .await?;
        let asked = TimeZone::get(timezone).map_err(|_| ServiceError::UnknownTimezone)?;
        // Before anyone has to wait for the board. What is newer by then is read again.
        let early = self.early_results(campaign);
        let early = early.instrument(info_span!("fetch results")).await?;

        let user = context.user();
        let (mut open, done) = self.start(campaign, batch, user).await?;
        if let Some(seq) = done {
            return Ok(seq);
        }
        let zone = open
            .report_timezone(asked.iana_name().unwrap_or(timezone))
            .await?;
        let zone = TimeZone::get(&zone)
            .map_err(|_| ServiceError::Internal("the timezone of a report is unknown"))?;
        let now_is = open.campaign().await?.ok_or(ServiceError::NotFound)?;
        let (known, stored) = (open.runs().await?, open.stored_results().await?);
        let runs = self.put_together(&known, stored, early).await?.runs;
        let ops = info_span!("write report").in_scope(|| {
            let sight = Sight::new(&open.board, version);
            let facts = Facts {
                project: &project.name,
                campaign: &now_is.name,
                sight: &sight,
                runs: &runs,
                // Until a person confirms them, limits count as not set.
                limits: now_is.slas.as_ref().filter(|_| now_is.slas_confirmed),
                calculation: CALCULATION,
                zone: &zone,
            };
            updates(&write(&facts, words), version, &open.board)
        });
        if ops.is_empty() {
            return Ok(open.board.seq().0);
        }
        let paragraphs = ops.len();
        let batch = Batch {
            id: batch,
            campaign,
            actor: Actor::Algorithm {
                name: ALGORITHM.to_owned(),
                version: VERSION.to_owned(),
                started_by: Some(user),
            },
            at: now(),
        };
        let (board, records) = change(&open.board, &batch, Action::Do(ops))?;
        open.save(&board, &records).await?;
        let (seq, kind) = (board.seq().0, name_of(version));
        global::meter("redthread")
            .u64_counter("redthread.reports.updated")
            .build()
            .add(1, &[KeyValue::new("version", kind)]);
        tracing::info!(%user, %campaign, version = kind, seq, paragraphs, "a report was updated");
        Ok(seq)
    }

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
        let kind = name_of(version);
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
        let stored = self.store.stored_results(campaign).await?;
        self.put_together(&known, stored, BTreeMap::new()).await
    }

    /// The newest results, by where they are stored.
    async fn early_results(
        &self,
        campaign: CampaignId,
    ) -> Result<BTreeMap<String, AnalysisResult>> {
        let mut results = BTreeMap::new();
        for stored in self.store.stored_results(campaign).await? {
            if stored.is_newest
                && let Some(result) = self.stored(&stored.result).await?
            {
                results.insert(stored.result, result);
            }
        }
        Ok(results)
    }

    /// Reads the results that aren't in `early`.
    async fn put_together(
        &self,
        known: &[(RunRow, RunFiles)],
        stored: Vec<StoredResult>,
        mut early: BTreeMap<String, AnalysisResult>,
    ) -> Result<Measured> {
        let mut runs: Vec<ReportRun> = Vec::new();
        for stored in stored {
            let run = known.iter().find(|(run, _)| run.id == stored.run);
            let Some((run, _)) = run.filter(|_| stored.is_newest) else {
                continue;
            };
            let result = match early.remove(&stored.result) {
                Some(result) => Some(result),
                None => self.stored(&stored.result).await?,
            };
            // It is gone when a newer one just took its place.
            if let Some(result) = result {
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

fn name_of(version: ReportVersion) -> &'static str {
    match version {
        ReportVersion::Internal => "internal",
        ReportVersion::Client => "client",
    }
}
