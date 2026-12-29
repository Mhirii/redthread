//! The report of a campaign: its paragraphs on the board, and the file.

use std::collections::{BTreeMap, BTreeSet};

use jiff::tz::TimeZone;
use opentelemetry::{KeyValue, global};
use redthread_analysis::CALCULATION;
use redthread_core::{
    Action, Actor, AnalysisResult, Batch, BatchId, Board, CampaignId, FileId, LoadProblem,
    LoadProblemKind, NodeId, Op, ParagraphId, ReportVersion, Role, RunId, Section, change,
};
use redthread_report::{
    Facts, Part, Picture, Report, ReportRun, RunFacts, Said, Sight, Stat, Table, WithoutCause,
    Wording, Words, as_stored, markdown, new_runs, screenshots, slides, stats, updates,
    what_matters, without_cause, write,
};
use redthread_storage::{RunFiles, RunRow, StoredResult};
use tracing::{Instrument, info_span};

use crate::board::{by, now};
use crate::campaigns::Campaign;
use crate::incidents::problems_in;
use crate::{AuthContext, Result, Service, ServiceError};

/// Who the paragraphs are by.
const ALGORITHM: &str = "report";
const VERSION: &str = "1";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReportFile {
    pub name: String,
    pub bytes: Vec<u8>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ReportFormat {
    Markdown,
    PowerPoint,
}

impl ReportFormat {
    fn end(self) -> &'static str {
        match self {
            Self::Markdown => "md",
            Self::PowerPoint => "pptx",
        }
    }
}

/// What someone should know before a file goes out.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Unexplained {
    /// Confirmed causes that the client can't see.
    pub causes: usize,
    /// Broken limits that only the file for us explains.
    pub limits: usize,
    /// Runs with files but without current results. They are in neither file.
    pub waiting: usize,
    /// Those that a file can have.
    pub runs: Vec<FileRun>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FileRun {
    pub id: RunId,
    pub name: Option<String>,
    /// Its place in the campaign, for one without a name.
    pub number: i32,
    /// Over a limit, with a finding, or the baseline, for the versions in which it is.
    pub matters_to: BTreeSet<ReportVersion>,
}

/// One version of the report. Without sections, nobody has let it be written yet.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StoredReport {
    pub title: String,
    /// The few numbers that say the most.
    pub stats: Vec<Stat>,
    pub sections: Vec<StoredSection>,
    /// Those that it covers.
    pub runs: Vec<RunFacts>,
    /// The names of those that came since.
    pub new_runs: Vec<String>,
    /// How many sentences an update would write.
    pub updates: usize,
    pub without_cause: Vec<WithoutCause>,
    /// Findings and recommendations of our version that this one leaves out. Only for its editor.
    pub hidden: Vec<Hidden>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Hidden {
    pub place: Section,
    pub name: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StoredSection {
    pub place: Section,
    pub heading: String,
    pub sentences: Vec<StoredSentence>,
    /// As they are now, of the runs that the report covers.
    pub tables: Vec<Table>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StoredSentence {
    pub id: ParagraphId,
    pub text: String,
    pub rests_on: BTreeSet<NodeId>,
    /// By a person, so an update leaves it alone.
    pub is_edited: bool,
    /// What the writer would say now, when that is something else than back then.
    pub instead: Option<String>,
}

/// What was found and what to do about it, where only our version has it.
fn left_out(ours: Report, theirs: &Report) -> Vec<Hidden> {
    let sections = ours.sections.into_iter().filter(|section| {
        let part = section.place.part();
        let is_found = matches!(part, Part::Findings | Part::Recommendations);
        is_found && theirs.sections.iter().all(|it| it.place != section.place)
    });
    let hidden = sections.map(|it| Hidden {
        place: Section::from(&it.place),
        name: it.heading,
    });
    hidden.collect()
}

/// What the logs of each run say about the load generator.
type Logs = BTreeMap<RunId, Vec<(FileId, Vec<LoadProblem>)>>;

struct Measured {
    runs: Vec<ReportRun>,
    waiting: usize,
}

impl Service {
    /// Writes one version of the report on the board, or brings it up to date, and answers with the
    /// board's position. What a person edited stays, and so does a sentence that still says the
    /// same. It is one step for undo, of the person who asked. Without a difference it changes
    /// nothing. The first time, `timezone` becomes that of the report. An agent only writes the
    /// version for us.
    pub async fn write_report(
        &self,
        context: &AuthContext,
        campaign: CampaignId,
        batch: BatchId,
        version: ReportVersion,
        timezone: &str,
        words: &Words,
    ) -> Result<u64> {
        may_write(context, version)?;
        let asked = TimeZone::get(timezone).map_err(|_| ServiceError::UnknownTimezone)?;
        let user = context.user();
        let by = Batch {
            id: batch,
            campaign,
            actor: Actor::Algorithm {
                name: ALGORITHM.to_owned(),
                version: VERSION.to_owned(),
                started_by: Some(user),
            },
            at: now(),
        };
        let first = asked.iana_name().unwrap_or(timezone);
        let ops = |report: &Report, board: &Board| Ok(updates(report, version, board));
        let (seq, paragraphs) = self
            .change_report(context, by, version, first, words, ops)
            .await?;
        if paragraphs > 0 {
            let kind = name_of(version);
            global::meter("redthread")
                .u64_counter("redthread.reports.updated")
                .build()
                .add(1, &[KeyValue::new("version", kind)]);
            tracing::info!(%user, %campaign, version = kind, seq, paragraphs, "a report was updated");
        }
        Ok(seq)
    }

    /// Someone's own sentence for paragraphs, or what the writer says again, or that it is still
    /// true. It is one step for undo. Only for paragraphs that are stored. An agent only does it in
    /// the version for us, and the board refuses it for what a person edited.
    pub async fn word_paragraphs(
        &self,
        context: &AuthContext,
        campaign: CampaignId,
        batch: BatchId,
        version: ReportVersion,
        wordings: Vec<(ParagraphId, Wording)>,
        words: &Words,
    ) -> Result<u64> {
        may_write(context, version)?;
        let (user, count) = (context.user(), wordings.len());
        let by = by(context, batch, campaign);
        let ops = |report: &Report, board: &Board| {
            let said = Said::all(report, version, board);
            let ops = wordings.into_iter().map(|(paragraph, wording)| {
                let said = said.iter().find(|it| it.id == paragraph);
                let op = said.and_then(|it| it.reworded(version, board, wording));
                op.ok_or(ServiceError::NotFound)
            });
            ops.collect()
        };
        // One that is stored has a timezone already.
        let (seq, _) = self
            .change_report(context, by, version, "UTC", words, ops)
            .await?;
        global::meter("redthread")
            .u64_counter("redthread.reports.worded")
            .build()
            .add(1, &[KeyValue::new("version", name_of(version))]);
        tracing::info!(%user, %campaign, count, seq, "paragraphs were worded");
        Ok(seq)
    }

    /// Changes the paragraphs of one version while nobody else can change the board. Answers with
    /// the board's position, and how many it wrote.
    async fn change_report(
        &self,
        context: &AuthContext,
        batch: Batch,
        version: ReportVersion,
        timezone: &str,
        words: &Words,
        ops: impl FnOnce(&Report, &Board) -> Result<Vec<Op>>,
    ) -> Result<(u64, usize)> {
        let campaign = batch.campaign;
        let found = self.reported_campaign(context, campaign).await?;
        let project = self
            .require_project_role(context, found.project, Role::Edit)
            .await?;
        // Before anyone has to wait for the board. What is newer by then is read again.
        let early = self.early_results(campaign);
        let early = early.instrument(info_span!("fetch results")).await?;
        let (mut open, done) = self.start(campaign, batch.id, context.user()).await?;
        if let Some(seq) = done {
            return Ok((seq, 0));
        }
        let zone = zone_of(&open.report_timezone(timezone).await?)?;
        let now_is = open.campaign().await?.ok_or(ServiceError::NotFound)?;
        let (known, stored) = (open.runs().await?, open.stored_results().await?);
        // Over the connection that holds the board. Another one may never come free, when all of
        // them wait for this board.
        let mut logs = Logs::new();
        for run in stored.iter().map(|it| it.run) {
            logs.insert(run, problems_in(open.files(run).await?));
        }
        let runs = self.put_together(&known, stored, &logs, early).await?.runs;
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
            ops(&write(&facts, words), &open.board)
        })?;
        if ops.is_empty() {
            return Ok((open.board.seq().0, 0));
        }
        let paragraphs = ops.len();
        let (board, records) = change(&open.board, &batch, Action::Do(ops))?;
        open.save(&board, &records).await?;
        Ok((board.seq().0, paragraphs))
    }

    /// One version as it is stored, with what the writer would say otherwise by now.
    pub async fn report(
        &self,
        context: &AuthContext,
        campaign: CampaignId,
        version: ReportVersion,
        words: &Words,
    ) -> Result<StoredReport> {
        let found = self.reported_campaign(context, campaign).await?;
        let project = self
            .require_project_role(context, found.project, Role::Edit)
            .await?;
        let measured = self.measured(campaign);
        let measured = measured.instrument(info_span!("fetch results")).await?;
        let board = self.store.board(campaign).await?;
        let zone = self.store.report_timezone(campaign).await?;
        let zone = zone_of(zone.as_deref().unwrap_or("UTC"))?;
        let sight = Sight::new(&board, version);
        let limits = found.sla.as_ref().filter(|it| it.confirmed);
        let facts = Facts {
            project: &project.name,
            campaign: &found.name,
            sight: &sight,
            runs: &measured.runs,
            limits: limits.map(|it| &it.rules),
            calculation: CALCULATION,
            zone: &zone,
        };
        let report = info_span!("write report").in_scope(|| write(&facts, words));
        let hidden = match version {
            ReportVersion::Internal => Vec::new(),
            ReportVersion::Client => {
                let sight = Sight::new(&board, ReportVersion::Internal);
                let ours = write(
                    &Facts {
                        sight: &sight,
                        ..facts
                    },
                    words,
                );
                left_out(ours, &report)
            }
        };
        let all = Said::all(&report, version, &board);
        let new = new_runs(&all, measured.runs.iter().map(|it| it.id));
        let tested = measured
            .runs
            .iter()
            .map(|it| RunFacts::of(it, &facts, words));
        let (new_runs, runs): (Vec<_>, Vec<_>) = tested.partition(|it| new.contains(&it.id));
        // The numbers are of the same runs as the sentences.
        let covered: Vec<ReportRun> = measured
            .runs
            .iter()
            .filter(|it| !new.contains(&it.id))
            .cloned()
            .collect();
        let facts = Facts {
            runs: &covered,
            ..facts
        };
        let is_written = all.iter().any(|it| it.stored.is_some());
        let numbers = if is_written {
            write(&facts, words).sections
        } else {
            Vec::new()
        };
        let sections = numbers
            .into_iter()
            .filter_map(|section| {
                let own = all
                    .iter()
                    .filter(|it| *it.place == section.place && it.stored.is_some());
                let sentences: Vec<_> = own
                    .map(|said| StoredSentence {
                        id: said.id,
                        text: said.text().to_owned(),
                        rests_on: said.written.rests_on.clone(),
                        is_edited: said.current().is_some_and(|it| it.edited_by.is_some()),
                        instead: said.instead().map(str::to_owned),
                    })
                    .collect();
                let tables = match section.place.part() {
                    Part::HowWeTested | Part::Results => section.tables,
                    // The page has no place for the others yet.
                    Part::Summary | Part::Findings | Part::Recommendations => Vec::new(),
                };
                let is_empty = sentences.is_empty() && tables.is_empty();
                (!is_empty).then(|| StoredSection {
                    place: Section::from(&section.place),
                    heading: section.heading,
                    sentences,
                    tables,
                })
            })
            .collect();
        Ok(StoredReport {
            title: report.title.clone(),
            stats: if is_written {
                stats(&facts, words)
            } else {
                Vec::new()
            },
            sections,
            runs,
            new_runs: new_runs.into_iter().map(|it| it.name).collect(),
            updates: updates(&report, version, &board).len(),
            without_cause: without_cause(&sight, &measured.runs, words),
            hidden,
        })
    }

    /// As one file. Its times are in this time zone, or in that of the stored report.
    /// Without a choice, every run with results is in it.
    pub async fn report_file(
        &self,
        context: &AuthContext,
        campaign: CampaignId,
        (version, format): (ReportVersion, ReportFormat),
        chosen: Option<&BTreeSet<RunId>>,
        timezone: &str,
        words: &Words,
    ) -> Result<ReportFile> {
        let found = self.reported_campaign(context, campaign).await?;
        let mut zone = TimeZone::get(timezone).map_err(|_| ServiceError::UnknownTimezone)?;
        let project = self
            .require_project_role(context, found.project, Role::Edit)
            .await?;
        let measured = self.measured(campaign);
        let measured = measured.instrument(info_span!("fetch results")).await?;
        let board = self.store.board(campaign).await?;
        let mut stored = board.paragraphs().values();
        // Its sentences name times, and all of them have to be in one timezone.
        if stored.any(|it| it.version == version)
            && let Some(own) = self.store.report_timezone(campaign).await?
        {
            zone = zone_of(&own)?;
        }
        let sight = Sight::new(&board, version);
        let pictures = match format {
            ReportFormat::Markdown => BTreeMap::new(),
            ReportFormat::PowerPoint => {
                let pictures = self.pictures(campaign, &sight);
                pictures.instrument(info_span!("fetch pictures")).await?
            }
        };
        let bytes: Result<Vec<u8>> = info_span!("write report").in_scope(|| {
            let mut runs = measured.runs;
            let every = runs.len();
            runs.retain(|it| chosen.is_none_or(|chosen| chosen.contains(&it.id)));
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
            let report = as_stored(write(&facts, words), version, &board, runs.len() == every);
            Ok(match format {
                ReportFormat::Markdown => {
                    markdown(&report, version == ReportVersion::Internal, words).into_bytes()
                }
                ReportFormat::PowerPoint => slides(&report, &facts, pictures, words)
                    .map_err(|_| ServiceError::Internal("the slides can't be packed"))?,
            })
        });
        let bytes = bytes?;
        let kind = name_of(version);
        global::meter("redthread")
            .u64_counter("redthread.reports.written")
            .build()
            .add(
                1,
                &[
                    KeyValue::new("version", kind),
                    KeyValue::new("format", format.end()),
                ],
            );
        let (user, size) = (context.user(), bytes.len());
        let end = format.end();
        tracing::info!(%user, %campaign, version = kind, format = end, bytes = size, "a report was written");
        Ok(ReportFile {
            name: format!("{}.{end}", words.file_name(&found.name, version)),
            bytes,
        })
    }

    /// The first screenshot of each finding that a slide can show. One that can't be read is left
    /// out, and the chart of the run stands there.
    async fn pictures(
        &self,
        campaign: CampaignId,
        sight: &Sight,
    ) -> Result<BTreeMap<NodeId, Picture>> {
        let mut pictures = BTreeMap::new();
        for (cause, files) in screenshots(sight) {
            for id in files {
                let Some(file) = self.picture_of(campaign, id).await? else {
                    continue;
                };
                let bytes = self
                    .files
                    .objects
                    .read(&file.object_key, 0..file.size)
                    .await;
                let picture = bytes.ok().and_then(|it| Picture::read(it.to_vec()));
                if let Some(picture) = picture {
                    pictures.insert(cause, picture);
                    break;
                }
            }
        }
        Ok(pictures)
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
        let versions = [ReportVersion::Internal, ReportVersion::Client].map(|version| {
            let matter = what_matters(&measured.runs, &Sight::new(&board, version));
            (
                version,
                matter.iter().map(|it| it.id).collect::<BTreeSet<_>>(),
            )
        });
        let runs = measured.runs.iter().map(|run| {
            let versions = versions.iter().filter(|(_, them)| them.contains(&run.id));
            FileRun {
                id: run.id,
                name: run.name.clone(),
                number: run.number,
                matters_to: versions.map(|(version, _)| *version).collect(),
            }
        });
        Ok(Unexplained {
            causes: counted.causes,
            limits: counted.limits,
            waiting: measured.waiting,
            runs: runs.collect(),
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
        let mut logs = Logs::new();
        for run in stored.iter().map(|it| it.run) {
            logs.insert(run, self.load_problems(run).await?);
        }
        self.put_together(&known, stored, &logs, BTreeMap::new())
            .await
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
        logs: &Logs,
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
                let logs = logs.get(&run.id).into_iter().flatten();
                let mut problems = logs.flat_map(|(_, problems)| problems);
                runs.push(ReportRun {
                    load_generator_decides: problems
                        .any(|it| load_generator_decides(it.kind, &result)),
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

/// What a client reads is only ever written by a person.
fn may_write(context: &AuthContext, version: ReportVersion) -> Result<()> {
    if version == ReportVersion::Client {
        context.session()?;
    }
    Ok(())
}

/// As the page of the run says it. Without ports, only the failures in the results are wrong. The
/// others change times too.
pub fn load_generator_decides(problem: LoadProblemKind, result: &AnalysisResult) -> bool {
    problem != LoadProblemKind::OutOfPorts || result.own_failures == 0 || result.own_failures_decide
}

fn name_of(version: ReportVersion) -> &'static str {
    match version {
        ReportVersion::Internal => "internal",
        ReportVersion::Client => "client",
    }
}

fn zone_of(name: &str) -> Result<TimeZone> {
    TimeZone::get(name).map_err(|_| ServiceError::Internal("the timezone of a report is unknown"))
}
