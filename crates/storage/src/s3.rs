//! Any S3-compatible storage, through `object_store`.

use std::fmt;
use std::ops::Range;
use std::time::{Duration, Instant};

use bytes::Bytes;
use futures_util::TryStreamExt;
use object_store::aws::{AmazonS3, AmazonS3Builder, AmazonS3ConfigKey};
use object_store::multipart::{MultipartStore, PartId};
use object_store::path::Path;
use object_store::{ClientOptions, Error, ObjectStore, ObjectStoreExt, RetryConfig};
use opentelemetry::{KeyValue, global};
use tracing::Instrument;

use crate::{ObjectError, ObjectWork, Objects};

const CONNECT_TIME: Duration = Duration::from_secs(5);
/// For one request. S3 can take a while to put the parts of a big file together.
const REQUEST_TIME: Duration = Duration::from_secs(120);
/// Someone is waiting for the answer, so a storage that is down is reported within seconds.
const RETRIES: usize = 3;
const RETRY_TIME: Duration = Duration::from_secs(20);

pub struct S3Settings {
    /// Unset for Amazon's own.
    pub endpoint: Option<String>,
    pub region: String,
    pub bucket: String,
    pub access_key: String,
    pub secret_key: String,
    /// The bucket is in the path of each address, not in its host name.
    pub path_style: bool,
}

#[derive(Debug, thiserror::Error)]
pub enum BadS3Settings {
    #[error("S3_ENDPOINT must look like https://s3.example.com, without a path")]
    Endpoint,
    #[error("the S3 settings can't be used")]
    Other,
}

pub struct S3(AmazonS3);

// Without the address and the credentials.
impl fmt::Debug for S3 {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("S3").finish_non_exhaustive()
    }
}

impl S3 {
    pub fn new(settings: S3Settings) -> Result<Self, BadS3Settings> {
        let mut options = ClientOptions::new()
            .with_connect_timeout(CONNECT_TIME)
            .with_timeout(REQUEST_TIME);
        let mut builder = AmazonS3Builder::new()
            .with_region(settings.region)
            .with_access_key_id(settings.access_key)
            .with_secret_access_key(settings.secret_key)
            .with_virtual_hosted_style_request(!settings.path_style)
            // Not every storage can delete several at once, and we never do.
            .with_config(AmazonS3ConfigKey::DisableBulkDelete, "true")
            .with_retry(RetryConfig {
                max_retries: RETRIES,
                retry_timeout: RETRY_TIME,
                ..RetryConfig::default()
            });
        if let Some(endpoint) = &settings.endpoint {
            let (scheme, host) = split(endpoint).ok_or(BadS3Settings::Endpoint)?;
            options = options.with_allow_http(scheme == "http");
            builder = builder.with_endpoint(if settings.path_style {
                format!("{scheme}://{host}")
            } else {
                format!("{scheme}://{}.{host}", settings.bucket)
            });
        }
        builder
            .with_bucket_name(settings.bucket)
            .with_client_options(options)
            .build()
            .map(Self)
            .map_err(|_| BadS3Settings::Other)
    }
}

fn split(endpoint: &str) -> Option<(&str, &str)> {
    let (scheme, host) = endpoint.trim_end_matches('/').split_once("://")?;
    let usable = matches!(scheme, "http" | "https")
        && !host.is_empty()
        && !host.contains(['/', '?', '#', '@', ' ']);
    usable.then_some((scheme, host))
}

/// The library's own text holds keys and addresses, so only the kind goes further.
#[expect(clippy::needless_pass_by_value, reason = "for map_err")]
fn kind(error: Error) -> ObjectError {
    match error {
        Error::NotFound { .. }
        | Error::PermissionDenied { .. }
        | Error::Unauthenticated { .. }
        | Error::AlreadyExists { .. }
        | Error::Precondition { .. } => ObjectError::Refused,
        _ => ObjectError::Unavailable,
    }
}

fn fine_when_gone(result: Result<(), Error>) -> Result<(), ObjectError> {
    match result {
        Ok(()) | Err(Error::NotFound { .. }) => Ok(()),
        Err(error) => Err(kind(error)),
    }
}

/// Gives a call its span and its metric.
fn traced<'a, T: Send + 'a>(
    operation: &'static str,
    work: impl Future<Output = Result<T, ObjectError>> + Send + 'a,
) -> ObjectWork<'a, T> {
    let work = async move {
        let started = Instant::now();
        let result = work.await;
        let outcome = if result.is_ok() { "done" } else { "failed" };
        global::meter("redthread")
            .f64_histogram("redthread.s3.duration")
            .with_unit("s")
            .build()
            .record(
                started.elapsed().as_secs_f64(),
                &[
                    KeyValue::new("operation", operation),
                    KeyValue::new("outcome", outcome),
                ],
            );
        result
    };
    Box::pin(work.instrument(tracing::info_span!("s3", operation)))
}

impl Objects for S3 {
    fn start<'a>(&'a self, key: &'a str) -> ObjectWork<'a, String> {
        traced("start", async move {
            self.0
                .create_multipart(&Path::from(key))
                .await
                .map_err(kind)
        })
    }

    fn send_part<'a>(
        &'a self,
        key: &'a str,
        upload: &'a str,
        number: u32,
        data: Bytes,
    ) -> ObjectWork<'a, String> {
        traced("send part", async move {
            // The library counts from 0, and adds 1 for S3.
            let index = number.checked_sub(1).ok_or(ObjectError::Refused)?;
            let part = self
                .0
                .put_part(
                    &Path::from(key),
                    &upload.to_owned(),
                    index as usize,
                    data.into(),
                )
                .await
                .map_err(kind)?;
            Ok(part.content_id)
        })
    }

    fn finish<'a>(
        &'a self,
        key: &'a str,
        upload: &'a str,
        parts: &'a [(u32, String)],
    ) -> ObjectWork<'a, ()> {
        traced("finish", async move {
            // The library numbers them by their place, so none may be missing.
            let complete = parts
                .iter()
                .map(|(number, _)| *number)
                .eq(1..=parts.len() as u32);
            if parts.is_empty() || !complete {
                return Err(ObjectError::Refused);
            }
            let tags = parts.iter().map(|(_, tag)| PartId {
                content_id: tag.clone(),
            });
            self.0
                .complete_multipart(&Path::from(key), &upload.to_owned(), tags.collect())
                .await
                .map(drop)
                .map_err(kind)
        })
    }

    fn abandon<'a>(&'a self, key: &'a str, upload: &'a str) -> ObjectWork<'a, ()> {
        traced("abandon", async move {
            fine_when_gone(
                self.0
                    .abort_multipart(&Path::from(key), &upload.to_owned())
                    .await,
            )
        })
    }

    fn size<'a>(&'a self, key: &'a str) -> ObjectWork<'a, Option<u64>> {
        traced("size", async move {
            match self.0.head(&Path::from(key)).await {
                Ok(found) => Ok(Some(found.size)),
                Err(Error::NotFound { .. }) => Ok(None),
                Err(error) => Err(kind(error)),
            }
        })
    }

    fn read<'a>(&'a self, key: &'a str, range: Range<u64>) -> ObjectWork<'a, Bytes> {
        traced("read", async move {
            self.0
                .get_range(&Path::from(key), range)
                .await
                .map_err(kind)
        })
    }

    fn list<'a>(&'a self, folder: &'a str) -> ObjectWork<'a, Vec<String>> {
        traced("list", async move {
            self.0
                .list(Some(&Path::from(folder)))
                .map_ok(|found| found.location.to_string())
                .try_collect()
                .await
                .map_err(kind)
        })
    }

    fn delete<'a>(&'a self, key: &'a str) -> ObjectWork<'a, ()> {
        traced("delete", async move {
            fine_when_gone(self.0.delete(&Path::from(key)).await)
        })
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, reason = "tests")]
mod tests {
    use super::*;

    fn with(endpoint: &str) -> Result<S3, BadS3Settings> {
        S3::new(S3Settings {
            endpoint: Some(endpoint.to_owned()),
            region: "us-east-1".to_owned(),
            bucket: "files".to_owned(),
            access_key: "marked".to_owned(),
            secret_key: "marked".to_owned(),
            path_style: true,
        })
    }

    #[test]
    fn a_wrong_address_is_refused_at_the_start() {
        for wrong in [
            "",
            "s3.example.com",
            "ftp://s3.example.com",
            "https://",
            "https://a/b",
        ] {
            assert!(
                matches!(with(wrong), Err(BadS3Settings::Endpoint)),
                "{wrong}"
            );
        }
        for right in ["https://s3.example.com", "http://127.0.0.1:9000/"] {
            assert!(!format!("{:?}", with(right).unwrap()).contains("marked"));
        }
    }
}
