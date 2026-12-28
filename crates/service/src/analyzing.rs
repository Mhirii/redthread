//! Works out what the results of a run show. First the rows go to S3 as Parquet, then the result.

use std::fs::File;
use std::io::{self, Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use opentelemetry::global;
use redthread_analysis::{CALCULATION, Resources, Run, RunWriter};
use redthread_core::{AnalysisResult, ElementId, FileKind, GroupedBy, PART_SIZE};
use redthread_ingest::jmx::Jmx;
use redthread_script::{Dependencies, Script};
use redthread_storage::{Analysis, AnalysisId, AnalysisKeys, StorageError};
use tempfile::TempDir;
use tokio::runtime::{Builder, Handle};
use tracing::{Instrument, info_span};

use crate::matching::{Model, ScriptFile};
use crate::operator::WorkerJobs;
use crate::reading::{End, MOST_STARTS, Signals, Trouble, Watched, jtl_settings, wait_after};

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
}

impl Findings {
    /// The names of the files, with the keys that they get.
    fn files<'a>(&self, keys: &'a AnalysisKeys) -> [(PathBuf, &'a str); 4] {
        [
            ("rows", &keys.rows),
            ("needs", &keys.needs),
            ("counts.parquet", &keys.counts),
            ("result", &keys.result),
        ]
        .map(|(name, key)| (self.folder.path().join(name), key.as_str()))
    }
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
                End::Done(Ok(())) => {
                    let done = Some((&analysis.keys, CALCULATION));
                    let unused = self.store.finish_analysis(id, done).await?;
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

    async fn find_and_store(&self, analysis: &Arc<Analysis>) -> Result<End<()>, StorageError> {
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
        self.send_files(analysis, &findings)
            .instrument(info_span!("store analysis"))
            .await
    }

    async fn send_files(
        &self,
        analysis: &Analysis,
        findings: &Findings,
    ) -> Result<End<()>, StorageError> {
        for (path, key) in findings.files(&analysis.keys) {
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
        self.write_rows(analysis, &known, folder.path(), signals)?;
        let result = info_span!("query rows")
            .in_scope(|| self.query(&known.script, known.by, folder.path(), signals))?;
        // Only fails for types that JSON can't hold.
        let result = serde_json::to_vec(&result).map_err(|_| Trouble::Panicked)?;
        std::fs::write(folder.path().join("result"), result)?;
        Ok(Findings { folder })
    }

    fn write_rows(
        &self,
        analysis: &Analysis,
        known: &Known,
        folder: &Path,
        signals: &Signals,
    ) -> Result<(), Trouble> {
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
        let results = analysis.files.iter();
        for file in results.filter(|file| file.kind == FileKind::Jtl) {
            let fetching = self
                .fetch(file.id, &file.object_key, file.size)
                .instrument(info_span!("fetch file"));
            let (copy, _) = Handle::current().block_on(unless_stopped(fetching, signals))?;
            let settings = jtl_settings(&file.settings, self.reading.jtl);
            info_span!("write rows")
                .in_scope(|| writer.add(Watched::new(copy, signals), &settings))
                .map_err(failed)?;
        }
        writer.finish().map_err(failed)?;
        Ok(())
    }

    fn query(
        &self,
        script: &Script,
        by: GroupedBy,
        folder: &Path,
        signals: &Signals,
    ) -> Result<AnalysisResult, Trouble> {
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
            let result = run.result(script, by).await;
            global::meter("redthread")
                .f64_histogram("redthread.query.memory")
                .with_unit("MiBy")
                .with_description("The most memory that the queries of an analysis used at once")
                .with_boundaries(vec![8.0, 32.0, 64.0, 128.0, 256.0, 512.0, 1024.0, 2048.0])
                .build()
                .record(megabytes(run.peak_memory()), &[]);
            result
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
