use datafusion::arrow::error::ArrowError;
use datafusion::error::DataFusionError;
use datafusion::parquet::errors::ParquetError;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error(transparent)]
    Read(#[from] redthread_ingest::Error),
    #[error("can't write the rows: {0}")]
    Write(#[from] ParquetError),
    #[error("can't put the rows together: {0}")]
    Columns(#[from] ArrowError),
    #[error("can't work out the figures: {0}")]
    Query(#[from] DataFusionError),
    #[error("can't read the file {0}: {1}")]
    Unreadable(&'static str, ParquetError),
    #[error("the file {0} isn't one of ours")]
    NotOurs(&'static str),
}

impl Error {
    /// What went wrong, without anything from the data, so that it can be logged.
    pub fn kind(&self) -> &'static str {
        match self {
            Self::Read(_) => "the results can't be read",
            Self::Write(_) | Self::Columns(_) => "the rows can't be written",
            Self::Query(error) => match error.find_root() {
                DataFusionError::ResourcesExhausted(_) => {
                    "a query needs more memory or disk than it may use"
                }
                _ => "a query failed",
            },
            Self::Unreadable(..) | Self::NotOurs(_) => "the rows can't be read again",
        }
    }
}
