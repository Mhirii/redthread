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
