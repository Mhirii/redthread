use std::collections::BTreeSet;
use std::fmt;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use jiff::SignedDuration;
use jiff::tz::TimeZone;
use redthread_core::{
    CampaignId, EvidenceContent, FileId, FileKind, FileState, NodeKind, Op, ReadOutcome,
    ReadSettings, ReadingState, RunId, ScriptRefusal, Timestamp, Viewer, clean_name, part_count,
    part_length, visible_to,
};
use redthread_ingest::Limits;
use redthread_storage::{Bytes, FileRow, NewFile, ObjectError, Objects};
use serde_json::Value;
use tracing::Instrument;
use uuid::Uuid;

use crate::{AuthContext, Queries, Result, Run, Service, ServiceError};

/// The biggest JMX. A real one is a few MB at most.
const JMX_LIMIT: u64 = 50 * 1024 * 1024;
const LOG_LIMIT: u64 = 1024 * 1024 * 1024;
/// The biggest picture. A screenshot of a large screen is a few MB.
const PICTURE_LIMIT: u64 = 10 * 1024 * 1024;
/// How much of a download is in memory at once.
const READ_SIZE: u64 = 8 * 1024 * 1024;

/// How long S3 gets to take one part.
const SEND_TIME: Duration = Duration::from_secs(60);
/// After this, whoever was sending a part is gone. Longer than anyone can be sending.
const CLAIM_TIME: SignedDuration = SignedDuration::from_secs(120);

/// Where files go, and how big they can be.
#[derive(Clone, Debug)]
pub struct Files {
    pub objects: Arc<dyn Objects>,
    pub jtl_limit: u64,
    /// For each question about a run, of which two run at once.
    pub queries: Queries,
    /// Holds what the memory of a question can't.
    pub temporary: PathBuf,
}

/// Whether the script results of a run are there.
#[derive(Debug, PartialEq, Eq)]
pub struct RunScript {
    pub state: ReadingState,
    /// Why there are none.
    pub refusal: Option<ScriptRefusal>,
}

/// What is known about the results of a run.
#[derive(Debug, Default)]
pub struct RunAnalysis {
    /// Whether the last result is up to date. `None` when the run has no results.
    pub state: Option<ReadingState>,
    /// The last `AnalysisResult`. It goes out as it was stored, also when an older version wrote it.
    pub result: Option<Value>,
    /// Edges between phases that a person moved for the files and settings there are now. While
    /// the state is waiting, the result can still be without them.
    pub edges: Option<Vec<Timestamp>>,
}

#[derive(Debug, PartialEq, Eq)]
pub struct File {
    pub id: FileId,
    pub run: RunId,
    pub name: String,
    pub kind: FileKind,
    pub size: u64,
    /// The load generator it came from, when there are several.
    pub injector: Option<String>,
    pub state: FileState,
    /// The numbers of the parts still to send.
    pub missing: Vec<u32>,
    /// Once every part arrived.
    pub reading: Option<ReadingState>,
    pub bytes_read: u64,
    pub settings: ReadSettings,
    /// It stays stored, and counts for nothing.
    pub left_out: bool,
    /// Chosen by a person, when no script includes all the others.
    pub main_script: bool,
    pub outcome: Option<ReadOutcome>,
}

impl From<FileRow> for File {
    fn from(row: FileRow) -> Self {
        let missing = match row.state {
            FileState::Uploaded => Vec::new(),
            FileState::Uploading => (1..=part_count(row.size))
                .filter_map(|number| u32::try_from(number).ok())
                .filter(|number| row.parts.binary_search(number).is_err())
                .collect(),
        };
        Self {
            id: row.id,
            run: row.run,
            name: row.name,
            kind: row.kind,
            size: row.size,
            injector: row.injector,
            state: row.state,
            missing,
            reading: (row.state == FileState::Uploaded).then_some(row.reading),
            bytes_read: row.bytes_read,
            settings: row.settings,
            left_out: row.left_out,
            main_script: row.main_script,
            outcome: row.outcome,
        }
    }
}

/// A file on its way to someone allowed to have it.
pub struct Download {
    pub name: String,
    pub size: u64,
    /// Of the file or the run, for the log.
    id: String,
    objects: Arc<dyn Objects>,
    key: String,
    first: Option<Bytes>,
    sent: u64,
}

// Without the key and the content.
impl fmt::Debug for Download {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Download")
            .field("size", &self.size)
            .field("sent", &self.sent)
            .finish_non_exhaustive()
    }
}

impl Download {
    async fn read(&self) -> Result<Bytes, ObjectError> {
        let end = self.size.min(self.sent + READ_SIZE);
        let data = self.objects.read(&self.key, self.sent..end).await?;
        // Anything shorter would end up as a damaged copy, or never end.
        if data.len() as u64 == end - self.sent {
            Ok(data)
        } else {
            Err(ObjectError::Refused)
        }
    }

    /// The next piece, or `None` at the end.
    pub async fn next(&mut self) -> Result<Option<Bytes>, ObjectError> {
        if self.sent == self.size {
            return Ok(None);
        }
        let data = match self.first.take() {
            Some(first) => first,
            None => self.read().await.inspect_err(|error| {
                tracing::warn!(id = self.id, %error, "a download broke off");
            })?,
        };
        self.sent += data.len() as u64;
        Ok(Some(data))
    }
}

fn check_settings(settings: &ReadSettings) -> Result<()> {
    match settings.timezone.as_deref().map(TimeZone::get) {
        Some(Err(_)) => Err(ServiceError::UnknownTimezone),
        _ => Ok(()),
    }
}

impl Service {
    /// Like a run, a file doesn't exist for a viewer. A picture only exists for whoever added it,
    /// and for those who see a card or a suggestion that shows it.
    pub(crate) async fn require_file(
        &self,
        context: &AuthContext,
        file: FileId,
    ) -> Result<FileRow> {
        let row = self.store.file(file).await?.ok_or(ServiceError::NotFound)?;
        self.hide_unless_editor(context, row.project).await?;
        if row.kind == FileKind::Picture
            && row.by != context.user()
            && !self
                .shown_pictures(context, row.run)
                .await?
                .contains(&row.id)
        {
            return Err(ServiceError::NotFound);
        }
        Ok(row)
    }

    /// The pictures that something shows on the board as this person sees it.
    async fn shown_pictures(&self, context: &AuthContext, run: RunId) -> Result<BTreeSet<FileId>> {
        let Some(run) = self.store.run(run).await? else {
            return Ok(BTreeSet::new());
        };
        let board = self.store.board(run.campaign).await?;
        let board = visible_to(&board, Viewer::Team(context.user()));
        let of_content = |content: &EvidenceContent| match content {
            EvidenceContent::File { file } => Some(*file),
            _ => None,
        };
        let of_node = |kind: &NodeKind| match kind {
            NodeKind::Evidence { content, .. } => of_content(content),
            _ => None,
        };
        let cards = board.nodes().values();
        let cards = cards.filter_map(|node| of_node(&node.content.kind));
        let ops = board.proposals().values().flat_map(|it| &it.ops);
        let suggested = ops.filter_map(|op| match op {
            Op::AddNode { content, .. } => of_node(&content.kind),
            Op::SetEvidence { content, .. } => of_content(content),
            _ => None,
        });
        Ok(cards.chain(suggested).collect())
    }

    /// The pictures of a run that this person added, or sees on the board.
    pub async fn run_pictures(&self, context: &AuthContext, run: RunId) -> Result<Vec<File>> {
        self.require_run_role(context, run).await?;
        let files = self.store.files(run).await?.into_iter();
        let pictures: Vec<_> = files.filter(|it| it.kind == FileKind::Picture).collect();
        if pictures.is_empty() {
            return Ok(Vec::new());
        }
        let shown = self.shown_pictures(context, run).await?;
        let theirs = pictures
            .into_iter()
            .filter(|it| it.by == context.user() || shown.contains(&it.id));
        Ok(theirs.map(File::from).collect())
    }

    /// Whether a card of this campaign can show this file as a picture.
    pub async fn check_picture(
        &self,
        context: &AuthContext,
        campaign: CampaignId,
        file: FileId,
    ) -> Result<bool> {
        self.require_file(context, file).await?;
        Ok(self.picture_of(campaign, file).await?.is_some())
    }

    /// A run with its files, and what is still missing of each.
    /// The script is `None` when the run has none. Pictures belong to the cards that show them, so
    /// they aren't here.
    pub async fn run(
        &self,
        context: &AuthContext,
        run: RunId,
    ) -> Result<(Run, Vec<File>, Option<RunScript>)> {
        self.require_run_role(context, run).await?;
        let found = self.store.run(run).await?.ok_or(ServiceError::NotFound)?;
        let files = self.store.files(run).await?;
        let script = self.store.script_state(run).await?.map(|found| RunScript {
            state: found.state,
            refusal: found.refusal,
        });
        let files = files
            .into_iter()
            .filter(|file| file.kind != FileKind::Picture)
            .map(File::from)
            .collect();
        Ok((found.into(), files, script))
    }

    pub async fn file(&self, context: &AuthContext, file: FileId) -> Result<File> {
        Ok(self.require_file(context, file).await?.into())
    }

    pub async fn start_upload(
        &self,
        context: &AuthContext,
        run: RunId,
        name: &str,
        size: u64,
        injector: Option<&str>,
        settings: &ReadSettings,
    ) -> Result<File> {
        check_settings(settings)?;
        let project = self.require_run_role(context, run).await?;
        let name = clean_name(name)?;
        let injector = injector.map(clean_name).transpose()?;
        let kind = FileKind::of(name).ok_or(ServiceError::UnsupportedFile)?;
        let limit = match kind {
            FileKind::Jtl => self.files.jtl_limit,
            FileKind::Jmx => JMX_LIMIT,
            FileKind::Log => LOG_LIMIT,
            FileKind::Metrics => Limits::METRICS.bytes,
            FileKind::Picture => PICTURE_LIMIT,
        };
        if size == 0 {
            return Err(ServiceError::EmptyFile);
        }
        if size > limit {
            return Err(ServiceError::FileTooBig);
        }

        let id = FileId(Uuid::new_v4().as_u128());
        // Starts with the project, so that everything of a project can be found and deleted.
        let key = format!("{project}/files/{id}");
        let upload = self.files.objects.start(&key).await?;
        let file = NewFile {
            id,
            run,
            name,
            kind,
            size,
            injector,
            object_key: &key,
            upload_id: &upload,
            settings,
        };
        let added = self.store.add_file(file, context.user()).await;
        if !matches!(added, Ok(true)) {
            // No row will ever lead to it.
            if let Err(error) = self.files.objects.abandon(&key, &upload).await {
                tracing::warn!(file = %id, %error, "an upload without a row is left in S3");
            }
            added?;
            return Err(ServiceError::NotFound);
        }
        tracing::info!(user = %context.user(), file = %id, "upload started");
        let row = self.store.file(id).await?;
        Ok(row.ok_or(ServiceError::NotFound)?.into())
    }

    /// How many bytes this part must have.
    pub async fn part_length(
        &self,
        context: &AuthContext,
        file: FileId,
        number: u32,
    ) -> Result<u64> {
        let row = self.require_file(context, file).await?;
        part_length(row.size, number.into()).ok_or(ServiceError::BadPart)
    }

    /// Sending a part again changes nothing: the first one stays. `turn` is dropped once the part
    /// has left the memory, which can be after the sender hung up.
    pub async fn send_part(
        &self,
        context: &AuthContext,
        file: FileId,
        number: u32,
        data: Bytes,
        turn: impl Send + 'static,
    ) -> Result<()> {
        let row = self.require_file(context, file).await?;
        if part_length(row.size, number.into()) != Some(data.len() as u64) {
            return Err(ServiceError::BadPart);
        }
        if row.state == FileState::Uploaded || row.parts.contains(&number) {
            return Ok(());
        }
        if !self.store.claim_part(file, number, CLAIM_TIME).await? {
            let now = self.require_file(context, file).await?;
            let arrived = now.state == FileState::Uploaded || now.parts.contains(&number);
            return if arrived {
                Ok(())
            } else {
                Err(ServiceError::PartBusy)
            };
        }
        // On its own, so that the claim is settled even when the sender hangs up now.
        let service = self.clone();
        let work = async move {
            let _turn = turn;
            service.store_claimed_part(row, number, data).await
        };
        tokio::spawn(work.instrument(tracing::Span::current()))
            .await
            .map_err(|_| ServiceError::Internal("storing a part panicked"))?
    }

    async fn store_claimed_part(&self, file: FileRow, number: u32, data: Bytes) -> Result<()> {
        let sending = self
            .files
            .objects
            .send_part(&file.object_key, &file.upload_id, number, data);
        let sent = tokio::time::timeout(SEND_TIME, sending).await;
        match sent.unwrap_or(Err(ObjectError::Unavailable)) {
            Ok(tag) => Ok(self.store.add_part(file.id, number, &tag).await?),
            Err(error) => {
                self.store.release_part(file.id, number).await?;
                Err(error.into())
            }
        }
    }

    /// Puts the parts together. It can be asked again at any point, also after a server died
    /// halfway, and by two people at once.
    pub async fn finish_upload(&self, context: &AuthContext, file: FileId) -> Result<File> {
        let row = self.require_file(context, file).await?;
        if row.state == FileState::Uploaded {
            return Ok(row.into());
        }
        if row.parts.len() as u64 != part_count(row.size) {
            return Err(ServiceError::PartsMissing(File::from(row).missing));
        }
        let objects = &self.files.objects;
        let parts = self.store.parts(file).await?;
        if let Err(error) = objects
            .finish(&row.object_key, &row.upload_id, &parts)
            .await
        {
            // An earlier try may have got this far without telling Postgres.
            if objects.size(&row.object_key).await? != Some(row.size) {
                return Err(error.into());
            }
        }
        if self.store.finish_file(file).await? {
            tracing::info!(user = %context.user(), %file, "upload finished");
        }
        let row = self.store.file(file).await?;
        Ok(row.ok_or(ServiceError::NotFound)?.into())
    }

    /// Changes how a file is read, and whether it counts. It is read again when that can change
    /// the result, or when we failed to read it.
    pub async fn set_read_settings(
        &self,
        context: &AuthContext,
        file: FileId,
        settings: &ReadSettings,
        left_out: bool,
        main_script: bool,
    ) -> Result<File> {
        let found = self.require_file(context, file).await?;
        if found.kind == FileKind::Picture {
            return Err(ServiceError::UnsupportedFile);
        }
        if main_script && found.kind != FileKind::Jmx {
            return Err(ServiceError::NotAScript);
        }
        check_settings(settings)?;
        if !self
            .store
            .set_read_settings(file, settings, left_out, main_script)
            .await?
        {
            return Err(ServiceError::NotFound);
        }
        tracing::info!(user = %context.user(), %file, "read settings changed");
        let row = self.store.file(file).await?;
        Ok(row.ok_or(ServiceError::NotFound)?.into())
    }

    /// The script results of a run, as JSON. The last ones, also while newer ones are worked out.
    pub async fn script_results(&self, context: &AuthContext, run: RunId) -> Result<Download> {
        self.require_run_role(context, run).await?;
        let objects = &self.files.objects;
        // A newer answer can replace the object between the two questions.
        for _ in 0..2 {
            let found = self.store.script_state(run).await?;
            let key = found.and_then(|found| found.object_key);
            let key = key.ok_or(ServiceError::NotFound)?;
            if let Some(size) = objects.size(&key).await? {
                let mut download = Download {
                    name: "script.json".to_owned(),
                    size,
                    id: run.to_string(),
                    objects: Arc::clone(objects),
                    key,
                    first: None,
                    sent: 0,
                };
                download.first = Some(download.read().await?);
                return Ok(download);
            }
        }
        Err(ServiceError::NotFound)
    }

    /// Only how far the analysis is, without its result. `None` when the run has no results.
    pub async fn analysis_state(
        &self,
        context: &AuthContext,
        run: RunId,
    ) -> Result<Option<ReadingState>> {
        self.require_run_role(context, run).await?;
        let found = self.store.analysis_state(run).await?;
        Ok(found.map(|found| found.state))
    }

    pub async fn analysis(&self, context: &AuthContext, run: RunId) -> Result<RunAnalysis> {
        self.require_run_role(context, run).await?;
        let objects = &self.files.objects;
        // A newer result can replace the object between the two questions.
        for _ in 0..2 {
            let Some(found) = self.store.analysis_state(run).await? else {
                return Ok(RunAnalysis::default());
            };
            let mut answer = RunAnalysis {
                state: Some(found.state),
                result: None,
                edges: found.edges,
            };
            let Some(key) = found.object_key else {
                return Ok(answer);
            };
            if let Some(size) = objects.size(&key).await? {
                let text = objects.read(&key, 0..size).await?;
                answer.result = serde_json::from_slice(&text)
                    .map_err(|_| ServiceError::Internal("a stored result can't be read"))?;
                return Ok(answer);
            }
        }
        Err(ServiceError::NotFound)
    }

    pub async fn download(&self, context: &AuthContext, file: FileId) -> Result<Download> {
        let row = self.require_file(context, file).await?;
        if row.state != FileState::Uploaded {
            return Err(ServiceError::PartsMissing(File::from(row).missing));
        }
        let mut download = Download {
            name: row.name,
            size: row.size,
            id: file.to_string(),
            objects: Arc::clone(&self.files.objects),
            key: row.object_key,
            first: None,
            sent: 0,
        };
        // Before the answer starts, so that a failure can still be reported.
        download.first = Some(match download.read().await {
            // Its object may just have been replaced by one with the same content.
            Err(ObjectError::Refused) => {
                download.key = self.require_file(context, file).await?.object_key;
                download.read().await?
            }
            first => first?,
        });
        tracing::info!(user = %context.user(), %file, "file downloaded");
        Ok(download)
    }
}
