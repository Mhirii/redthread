//! The three Parquet files of a run where they are stored, read in pieces and never as a whole.

use std::fmt;
use std::ops::Range;
use std::pin::Pin;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use bytes::Bytes;
use datafusion::object_store::path::Path;
use datafusion::object_store::{
    Attributes, CopyOptions, Error, Extensions, GetOptions, GetResult, GetResultPayload,
    ListResult, MultipartUpload, ObjectMeta, ObjectStore, PutMultipartOptions, PutOptions,
    PutPayload, PutResult, Result,
};
use futures_util::StreamExt;
use futures_util::future::BoxFuture;
use futures_util::stream::{self, BoxStream};

/// These bytes of a file, or nothing when they can't be read.
pub type Piece = BoxFuture<'static, Option<Bytes>>;

/// A file somewhere else, of which any part can be read.
#[derive(Clone)]
pub struct StoredFile {
    pub size: u64,
    pub read: Arc<dyn Fn(Range<u64>) -> Piece + Send + Sync>,
}

/// What a [`RunWriter`](crate::RunWriter) and a [`Run`](crate::Run) wrote.
#[derive(Clone)]
pub struct StoredRun {
    pub rows: StoredFile,
    pub needs: StoredFile,
    pub counts: StoredFile,
}

impl StoredRun {
    fn file(&self, name: &str) -> Option<&StoredFile> {
        match name {
            "rows" => Some(&self.rows),
            "needs" => Some(&self.needs),
            "counts" => Some(&self.counts),
            _ => None,
        }
    }
}

/// How DataFusion sees them: a storage with three files that only gives.
pub(crate) struct Shelf {
    pub(crate) run: StoredRun,
    /// A piece couldn't be read, so an error isn't the fault of the query.
    pub(crate) broken: Arc<AtomicBool>,
}

type Work<'a, T> = Pin<Box<dyn Future<Output = Result<T>> + Send + 'a>>;

fn refused() -> Error {
    Error::NotSupported {
        source: "these files are only read".into(),
    }
}

impl Shelf {
    async fn get(&self, location: &Path, options: GetOptions) -> Result<GetResult> {
        let Some(file) = self.run.file(location.as_ref()) else {
            return Err(Error::NotFound {
                path: location.to_string(),
                source: "there is no such file".into(),
            });
        };
        let failed = |source| Error::Generic {
            store: "run",
            source,
        };
        let range = match &options.range {
            Some(range) => range
                .as_range(file.size)
                .map_err(|error| failed(Box::new(error)))?,
            None => 0..file.size,
        };
        let data = if options.head {
            Bytes::new()
        } else {
            let data = (file.read)(range.clone()).await;
            let whole = data.filter(|data| data.len() as u64 == range.end - range.start);
            whole.ok_or_else(|| {
                self.broken.store(true, Ordering::Relaxed);
                failed("a piece can't be read".into())
            })?
        };
        Ok(GetResult {
            payload: GetResultPayload::Stream(stream::iter([Ok(data)]).boxed()),
            meta: ObjectMeta {
                location: location.clone(),
                last_modified: std::time::SystemTime::UNIX_EPOCH.into(),
                size: file.size,
                e_tag: None,
                version: None,
            },
            range,
            attributes: Attributes::default(),
            extensions: Extensions::default(),
        })
    }
}

impl fmt::Debug for Shelf {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("the files of a run")
    }
}

impl fmt::Display for Shelf {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Debug::fmt(self, f)
    }
}

/// Written out as `async_trait` would, which isn't among our own dependencies.
impl ObjectStore for Shelf {
    fn get_opts<'a, 'b, 'c>(
        &'a self,
        location: &'b Path,
        options: GetOptions,
    ) -> Work<'c, GetResult>
    where
        'a: 'c,
        'b: 'c,
        Self: 'c,
    {
        Box::pin(self.get(location, options))
    }

    fn put_opts<'a, 'b, 'c>(
        &'a self,
        _location: &'b Path,
        _payload: PutPayload,
        _options: PutOptions,
    ) -> Work<'c, PutResult>
    where
        'a: 'c,
        'b: 'c,
        Self: 'c,
    {
        Box::pin(async { Err(refused()) })
    }

    fn put_multipart_opts<'a, 'b, 'c>(
        &'a self,
        _location: &'b Path,
        _options: PutMultipartOptions,
    ) -> Work<'c, Box<dyn MultipartUpload>>
    where
        'a: 'c,
        'b: 'c,
        Self: 'c,
    {
        Box::pin(async { Err(refused()) })
    }

    fn delete_stream(
        &self,
        _locations: BoxStream<'static, Result<Path>>,
    ) -> BoxStream<'static, Result<Path>> {
        stream::iter([Err(refused())]).boxed()
    }

    fn list(&self, _prefix: Option<&Path>) -> BoxStream<'static, Result<ObjectMeta>> {
        stream::iter([Err(refused())]).boxed()
    }

    fn list_with_delimiter<'a, 'b, 'c>(&'a self, _prefix: Option<&'b Path>) -> Work<'c, ListResult>
    where
        'a: 'c,
        'b: 'c,
        Self: 'c,
    {
        Box::pin(async { Err(refused()) })
    }

    fn copy_opts<'a, 'b, 'd, 'c>(
        &'a self,
        _from: &'b Path,
        _to: &'d Path,
        _options: CopyOptions,
    ) -> Work<'c, ()>
    where
        'a: 'c,
        'b: 'c,
        'd: 'c,
        Self: 'c,
    {
        Box::pin(async { Err(refused()) })
    }
}
