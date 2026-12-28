//! Where uploaded files are kept. Nothing outside this file's implementations knows which S3
//! client is used.

use std::fmt;
use std::ops::Range;
use std::pin::Pin;

use bytes::Bytes;

/// Its text never holds a key or an address.
#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
pub enum ObjectError {
    #[error("the file storage can't be reached")]
    Unavailable,
    #[error(
        "the file storage refused the request, which can be the bucket or the key in the settings"
    )]
    Refused,
}

pub type ObjectWork<'a, T> = Pin<Box<dyn Future<Output = Result<T, ObjectError>> + Send + 'a>>;

/// The few things Redthread asks of S3. Any replica can continue what another one started, because
/// all it needs is the key and the upload's ID.
pub trait Objects: fmt::Debug + Send + Sync + 'static {
    /// Starts an upload in parts, and returns its ID.
    fn start<'a>(&'a self, key: &'a str) -> ObjectWork<'a, String>;

    /// Stores a part and returns its tag. Parts are numbered from 1.
    fn send_part<'a>(
        &'a self,
        key: &'a str,
        upload: &'a str,
        number: u32,
        data: Bytes,
    ) -> ObjectWork<'a, String>;

    /// Puts the parts together. They come in order, each with its tag.
    fn finish<'a>(
        &'a self,
        key: &'a str,
        upload: &'a str,
        parts: &'a [(u32, String)],
    ) -> ObjectWork<'a, ()>;

    /// Drops an upload and its parts. Fine when it is gone already.
    fn abandon<'a>(&'a self, key: &'a str, upload: &'a str) -> ObjectWork<'a, ()>;

    /// The size of a finished file, or `None` when there is none.
    fn size<'a>(&'a self, key: &'a str) -> ObjectWork<'a, Option<u64>>;

    fn read<'a>(&'a self, key: &'a str, range: Range<u64>) -> ObjectWork<'a, Bytes>;

    /// The keys of every finished file in this folder and the ones below. A folder whose name only
    /// starts the same is another one.
    fn list<'a>(&'a self, folder: &'a str) -> ObjectWork<'a, Vec<String>>;

    /// Fine when it is gone already.
    fn delete<'a>(&'a self, key: &'a str) -> ObjectWork<'a, ()>;
}
