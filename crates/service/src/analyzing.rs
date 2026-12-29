//! Works out what the results of a run show. First the rows go to S3 as Parquet, then the result.
//! New limits, another baseline, moved phases and time that the board leaves out change nothing in
//! the rows, so then they come from S3.

use std::fs::File;
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use opentelemetry::global;
use redthread_analysis::{CALCULATION, FileRead, Resources, Run, RunWriter, Summary};
use redthread_core::{
    AnalysisResult, Cascades, Compared, Edges, ElementId, FileKind, GroupedBy, PART_SIZE, Phase,
};
use redthread_ingest::jmx::Jmx;
use redthread_script::{Dependencies, Script};
use redthread_storage::{
    Analysis, AnalysisId, AnalysisKeys, FinishedAnalysis, ObjectError, StorageError,
};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use tempfile::TempDir;
use tokio::runtime::{Builder, Handle};
use tracing::{Instrument, info_span};

use crate::matching::{Model, ScriptFile};
use crate::operator::WorkerJobs;
use crate::reading::{
    End, MOST_STARTS, PIECE, Signals, Trouble, Watched, jtl_settings, wait_after,
};

/// How soon the thread of an analysis notices that it has to stop.
const NOTICE: Duration = Duration::from_millis(100);
const MB: f64 = 1024.0 * 1024.0;

/// What the queries of an analysis may use, in bytes. What doesn't fit in the memory goes to the
/// disk.
#[derive(Clone, Copy, Debug)]
pub struct Queries {
    pub memory: usize,
    pub disk: u64,
}

/// The rows and the result of a run, still on this disk.
struct Findings {
    /// Deleted when this is dropped.
    folder: TempDir,
    keys: AnalysisKeys,
    /// False when they came from S3.
    has_new_rows: bool,
    /// The [`Reference`], as it is stored.
    reference: Value,
    /// The phases without what a person moved.
    guess: Vec<Phase>,
}

/// What the other runs of the campaign are compared with when this one is the baseline.
#[derive(Serialize, Deserialize)]
pub(crate) struct Reference {
    /// The objects of its scripts in S3. Files of one project with the same content share theirs.
    pub scripts: Vec<String>,
    pub summary: Summary,
}

impl Reference {
    fn new(analysis: &Analysis, summary: Summary) -> Self {
        let scripts = analysis.files.iter();
        let scripts = scripts.filter(|file| file.kind == FileKind::Jmx);
        let mut scripts: Vec<String> = scripts.map(|file| file.object_key.clone()).collect();
        scripts.sort_unstable();
        Self { scripts, summary }
    }

    /// `None` when there is nothing to compare with.
    fn against_baseline(&self, analysis: &Analysis) -> Option<Compared> {
        let baseline = analysis.baseline.as_ref()?;
        // An older version of ours may have written it otherwise. Then the baseline is analyzed
        // again, and after it this run.
        let other = Self::deserialize(&baseline.summary).ok()?;
        let comparison = self.summary.against(&other.summary);
        Some(Compared {
            baseline: baseline.run,
            same_scripts: self.scripts == other.scripts,
            same_load: comparison.is_same_load(),
            comparison,
        })
    }
}

impl Findings {
    /// The files to send, with the keys that they get.
    fn files(&self) -> Vec<(PathBuf, &str)> {
        let keys = &self.keys;
        let mut files = vec![("result", &keys.result)];
        if self.has_new_rows {
            files.extend([
                ("rows", &keys.rows),
                ("needs", &keys.needs),
                ("counts.parquet", &keys.counts),
                ("cascades", &keys.cascades),
            ]);
        }
        let files = files.into_iter();
        files
            .map(|(name, key)| (self.folder.path().join(name), key.as_str()))
            .collect()
    }
}

/// The rows in the folder, with what else the cascades need.
enum Rows {
    New(Vec<FileRead>),
    /// They were worked out with the rows, and don't depend on what changed.
    Stored(Cascades),
}

/// What the rows of a run are put next to. Empty when they are grouped by label.
struct Known {
    by: GroupedBy,
    script: Script,
    dependencies: Dependencies,
    labels: Vec<(String, ElementId)>,
}

impl WorkerJobs {
    pub(crate) async fn analyze(&self, id: AnalysisId) -> Result<(), StorageError> {
        let Some(analysis) = self.store.begin_analysis(id, MOST_STARTS).await? else {
            return Ok(());
        };
        let run = id.run;
        if let Some((key, upload)) = &analysis.last_upload
            && let Err(error) = self.objects.abandon(key, upload).await
        {
            tracing::warn!(%run, %error, "an upload of a dead worker may be left in S3");
        }
        if analysis.starts > MOST_STARTS {
            tracing::error!(%run, "gave up an analysis that never came to an end");
            return Ok(());
        }
        let analysis = Arc::new(analysis);
        let unused = if analysis.files.iter().any(|file| file.kind == FileKind::Jtl) {
            tracing::info!(%run, files = analysis.files.len(), "analysis started");
            match self.find_and_store(&analysis).await? {
                End::Outdated => self.store.unused_analysis(id, &analysis.keys).await?,
                End::Stopped => {
                    tracing::info!(%run, "analysis handed back");
                    return self.store.hand_back_analysis(id).await;
                }
                End::Done(Ok((keys, reference, guess))) => {
                    let done = FinishedAnalysis {
                        keys: &keys,
                        calculation: CALCULATION,
                        summary: &reference,
                        guess: &guess,
                    };
                    let unused = self.store.finish_analysis(id, Some(done)).await?;
                    tracing::info!(%run, "analysis done");
                    unused
                }
                End::Done(Err(trouble)) => {
                    let wait = wait_after(analysis.starts);
                    if let Some(wait) = wait {
                        let seconds = wait.as_secs();
                        tracing::warn!(%run, error = %trouble, seconds, "a run is analyzed again later");
                    } else {
                        tracing::error!(%run, error = %trouble, "gave up analyzing a run");
                    }
                    return self.store.fail_analysis(id, wait).await;
                }
            }
        } else {
            self.store.finish_analysis(id, None).await?
        };
        for key in unused {
            if let Err(error) = self.objects.delete(&key).await {
                tracing::warn!(%run, %error, "a part of an old analysis is left in S3");
            }
        }
        Ok(())
    }

    /// Returns where everything is, what other runs can be compared with, and the guessed phases.
    async fn find_and_store(
        &self,
        analysis: &Arc<Analysis>,
    ) -> Result<End<(AnalysisKeys, Value, Vec<Phase>)>, StorageError> {
        let signals = Signals::default();
        let work = self.find(analysis, &signals);
        let wanted = || self.store.analysis_is_wanted(analysis.id);
        let findings = match self.until_stopped(work, wanted, &signals).await? {
            End::Done(Ok(findings)) => findings,
            End::Done(Err(trouble)) => return Ok(End::Done(Err(trouble))),
            End::Stopped => return Ok(End::Stopped),
            End::Outdated => return Ok(End::Outdated),
        };
        // Not a part of the work, which can end halfway and would leave a rest in S3.
        let sending = self.send_files(analysis, &findings);
        let end = sending.instrument(info_span!("store analysis")).await?;
        Ok(match end {
            End::Done(done) => {
                End::Done(done.map(|()| (findings.keys, findings.reference, findings.guess)))
            }
            End::Stopped => End::Stopped,
            End::Outdated => End::Outdated,
        })
    }

    async fn send_files(
        &self,
        analysis: &Analysis,
        findings: &Findings,
    ) -> Result<End<()>, StorageError> {
        for (path, key) in findings.files() {
            let end = self.send_file(analysis.id, key, &path).await?;
            if !matches!(end, End::Done(Ok(()))) {
                return Ok(end);
            }
        }
        Ok(End::Done(Ok(())))
    }

    /// Sends a file to S3, unless this worker stops or something newer is asked for between two
    /// parts.
    async fn send_file(
        &self,
        id: AnalysisId,
        key: &str,
        path: &Path,
    ) -> Result<End<()>, StorageError> {
        let upload = match self.objects.start(key).await {
            Ok(upload) => upload,
            Err(error) => return Ok(End::Done(Err(error.into()))),
        };
        let end = match self.store.note_analysis_upload(id, key, &upload).await {
            Ok(()) => self.send_file_parts(id, key, &upload, path).await,
            Err(error) => Err(error),
        };
        if !matches!(end, Ok(End::Done(Ok(()))))
            && let Err(error) = self.objects.abandon(key, &upload).await
        {
            tracing::warn!(run = %id.run, %error, "a part of an analysis is left in S3");
        }
        end
    }

    async fn send_file_parts(
        &self,
        id: AnalysisId,
        key: &str,
        upload: &str,
        path: &Path,
    ) -> Result<End<()>, StorageError> {
        let mut tags = Vec::new();
        for number in 1.. {
            if *self.stop.borrow() {
                return Ok(End::Stopped);
            }
            if !self.store.analysis_is_wanted(id).await? {
                return Ok(End::Outdated);
            }
            match self.send_file_part(key, upload, path, number).await {
                Ok(Some(tag)) => tags.push((number, tag)),
                Ok(None) => break,
                Err(trouble) => return Ok(End::Done(Err(trouble))),
            }
        }
        let finished = self.objects.finish(key, upload, &tags).await;
        Ok(End::Done(finished.map_err(Trouble::from)))
    }

    /// `None` after the last part.
    async fn send_file_part(
        &self,
        key: &str,
        upload: &str,
        path: &Path,
        number: u32,
    ) -> Result<Option<String>, Trouble> {
        let path = path.to_owned();
        let read = tokio::task::spawn_blocking(move || {
            let mut file = File::open(path)?;
            file.seek(SeekFrom::Start(u64::from(number - 1) * PART_SIZE))?;
            let mut part = Vec::new();
            file.take(PART_SIZE).read_to_end(&mut part)?;
            Ok::<_, io::Error>(part)
        });
        let part = read.await??;
        if part.is_empty() {
            return Ok(None);
        }
        let tag = self.objects.send_part(key, upload, number, part.into());
        Ok(Some(tag.await?))
    }

    async fn find(&self, analysis: &Arc<Analysis>, signals: &Signals) -> Result<Findings, Trouble> {
        let scripts = if analysis.has_script {
            self.read_scripts(&analysis.files, signals).await?
        } else {
            Vec::new()
        };
        let (jobs, analysis, signals) = (self.clone(), Arc::clone(analysis), signals.clone());
        let span = tracing::Span::current();
        let work = move || span.in_scope(|| jobs.find_here(&analysis, scripts, &signals));
        tokio::task::spawn_blocking(work).await?
    }

    /// Off the async threads, because parsing and queries keep a thread busy for long.
    fn find_here(
        &self,
        analysis: &Analysis,
        scripts: Vec<ScriptFile>,
        signals: &Signals,
    ) -> Result<Findings, Trouble> {
        let folder = tempfile::Builder::new()
            .prefix("redthread-analysis-")
            .tempdir_in(&self.reading.folder)?;
        let known = known(analysis, scripts)?;
        let stored = self.stored_rows(analysis, folder.path(), signals)?;
        let has_new_rows = stored.is_none();
        let (keys, rows) = if let Some((keys, cascades)) = stored {
            (keys, Rows::Stored(cascades))
        } else {
            let read = self.write_rows(analysis, &known, folder.path(), signals)?;
            (analysis.keys.clone(), Rows::New(read))
        };
        let (result, cascades, reference) = info_span!("query rows")
            .in_scope(|| self.query(analysis, &known, rows, folder.path(), signals))?;
        for (name, text) in [
            ("result", serde_json::to_vec(&result)),
            ("cascades", serde_json::to_vec(&cascades)),
        ] {
            // Only fails for types that JSON can't hold.
            let text = text.map_err(|_| Trouble::Panicked)?;
            std::fs::write(folder.path().join(name), text)?;
        }
        let reference = serde_json::to_value(&reference).map_err(|_| Trouble::Panicked)?;
        Ok(Findings {
            folder,
            keys,
            has_new_rows,
            reference,
            guess: result.guess,
        })
    }

    /// Gets the rows of an earlier version from S3. `None` when they don't fit any more, or when a
    /// part of them is gone.
    fn stored_rows(
        &self,
        analysis: &Analysis,
        folder: &Path,
        signals: &Signals,
    ) -> Result<Option<(AnalysisKeys, Cascades)>, Trouble> {
        let stored = analysis.stored.as_ref();
        let Some(stored) = stored.filter(|stored| stored.calculation == CALCULATION) else {
            return Ok(None);
        };
        let keys = &stored.keys;
        let mut rows = File::create(folder.join("rows"))?;
        let mut cascades: Vec<u8> = Vec::new();
        let is_there = info_span!("fetch rows").in_scope(|| {
            Ok::<_, Trouble>(
                self.fetch_object(&keys.rows, &mut rows, signals)?
                    && self.fetch_object(&keys.cascades, &mut cascades, signals)?,
            )
        })?;
        if !is_there {
            tracing::warn!(run = %analysis.id.run, "stored rows are gone");
            return Ok(None);
        }
        let cascades: Option<Cascades> = serde_json::from_slice(&cascades).ok();
        Ok(cascades.map(|cascades| (keys.clone(), cascades)))
    }

    /// False when it isn't there.
    fn fetch_object(
        &self,
        key: &str,
        to: &mut impl Write,
        signals: &Signals,
    ) -> Result<bool, Trouble> {
        let runtime = Handle::current();
        let size = async { self.objects.size(key).await.map_err(Trouble::from) };
        let Some(size) = runtime.block_on(unless_stopped(size, signals))? else {
            return Ok(false);
        };
        let mut at = 0;
        while at < size {
            let end = size.min(at + PIECE);
            let piece = async { self.objects.read(key, at..end).await.map_err(Trouble::from) };
            let piece = runtime.block_on(unless_stopped(piece, signals))?;
            if piece.len() as u64 != end - at {
                return Err(ObjectError::Refused.into());
            }
            to.write_all(&piece)?;
            at = end;
        }
        Ok(true)
    }

    fn write_rows(
        &self,
        analysis: &Analysis,
        known: &Known,
        folder: &Path,
        signals: &Signals,
    ) -> Result<Vec<FileRead>, Trouble> {
        let failed = |error| match error {
            redthread_analysis::Error::Read(_) if signals.broken() => {
                Trouble::Disk(io::ErrorKind::Other)
            }
            redthread_analysis::Error::Read(_) => Trouble::ReadBefore,
            other => Trouble::Analysis(other.kind()),
        };
        let (rows, needs) = (
            File::create(folder.join("rows"))?,
            File::create(folder.join("needs"))?,
        );
        let mut writer =
            RunWriter::new(&known.script, &known.dependencies, rows, needs).map_err(failed)?;
        writer.choose(known.labels.clone());
        let mut read = Vec::new();
        let results = analysis.files.iter();
        for file in results.filter(|file| file.kind == FileKind::Jtl) {
            let fetching = self
                .fetch(file.id, &file.object_key, file.size)
                .instrument(info_span!("fetch file"));
            let (copy, _) = Handle::current().block_on(unless_stopped(fetching, signals))?;
            let settings = jtl_settings(&file.settings, self.reading.jtl);
            let added = info_span!("write rows")
                .in_scope(|| writer.add(Watched::new(copy, signals), &settings));
            read.push(added.map_err(failed)?);
        }
        writer.finish().map_err(failed)?;
        Ok(read)
    }

    fn query(
        &self,
        analysis: &Analysis,
        known: &Known,
        rows: Rows,
        folder: &Path,
        signals: &Signals,
    ) -> Result<(AnalysisResult, Cascades, Reference), Trouble> {
        let script = &known.script;
        let resources = Resources {
            memory: self.queries.memory,
            disk: self.queries.disk,
            temporary: folder.to_owned(),
            ..Resources::default()
        };
        // Of its own, so that long queries never hold up the other jobs and their heartbeats.
        let runtime = Builder::new_multi_thread()
            .worker_threads(resources.partitions)
            .enable_all()
            .build()?;
        let work = async {
            let run = Run::new(script, &folder.join("rows"), folder, &resources).await?;
            let found: Result<_, redthread_analysis::Error> = async {
                let cascades = match rows {
                    Rows::Stored(cascades) => cascades,
                    Rows::New(files) => {
                        let needs = folder.join("needs");
                        run.cascades(script, &known.dependencies, &needs, &files)
                            .await?
                    }
                };
                let slas = analysis.slas.as_ref();
                let edges = analysis.edges.as_ref();
                let fitting = edges.filter(|edges| edges.same_files);
                let fitting = fitting.map(|edges| &edges.moved);
                let left_out = &analysis.left_out;
                let result = run.result(script, known.by, &cascades, slas, fitting, left_out);
                let mut result = result.await?;
                if edges.is_some() && result.edges == Edges::Guessed {
                    result.edges = Edges::SetAside;
                }
                let phases: Vec<Phase> = result.phases.iter().map(|one| one.phase).collect();
                let summary = run
                    .summary(script, &phases, &cascades, &result.left_out)
                    .await?;
                let reference = Reference::new(analysis, summary);
                if let Some(judged) = &mut result.judged {
                    judged.against = reference.against_baseline(analysis);
                }
                Ok((result, cascades, reference))
            }
            .await;
            global::meter("redthread")
                .f64_histogram("redthread.query.memory")
                .with_unit("MiBy")
                .with_description("The most memory that the queries of an analysis used at once")
                .with_boundaries(vec![8.0, 32.0, 64.0, 128.0, 256.0, 512.0, 1024.0, 2048.0])
                .build()
                .record(megabytes(run.peak_memory()), &[]);
            found
        };
        let work = async {
            let result: Result<_, redthread_analysis::Error> = work.await;
            result.map_err(|error| Trouble::Analysis(error.kind()))
        };
        runtime.block_on(unless_stopped(work, signals))
    }
}

/// The script of the run, or an empty one that nothing matches.
fn known(analysis: &Analysis, scripts: Vec<ScriptFile>) -> Result<Known, Trouble> {
    if analysis.has_script
        && let Ok(model) = Model::new(scripts, analysis.corrections.clone())
    {
        return Ok(Known {
            by: GroupedBy::Script,
            script: model.script,
            dependencies: model.dependencies,
            labels: model.corrections.labels,
        });
    }
    let nothing = Jmx {
        elements: Vec::new(),
    };
    let script = Script::new(&nothing, &[]).map_err(|_| Trouble::ReadBefore)?;
    Ok(Known {
        by: GroupedBy::Label,
        dependencies: Dependencies::new(&script),
        script,
        labels: Vec::new(),
    })
}

/// For the thread of an analysis, which nobody can stop from outside. Its last answer is then
/// thrown away.
async fn unless_stopped<T>(
    work: impl Future<Output = Result<T, Trouble>>,
    signals: &Signals,
) -> Result<T, Trouble> {
    let stopped = async {
        while !signals.stopped() {
            tokio::time::sleep(NOTICE).await;
        }
    };
    tokio::select! {
        done = work => done,
        () = stopped => Err(Trouble::Disk(io::ErrorKind::Interrupted)),
    }
}

#[expect(clippy::cast_precision_loss, reason = "a metric")]
fn megabytes(bytes: u64) -> f64 {
    bytes as f64 / MB
}
