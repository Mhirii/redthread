use datafusion::arrow::error::ArrowError;
use datafusion::parquet::errors::ParquetError;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error(transparent)]
    Read(#[from] redthread_ingest::Error),
    #[error("can't write the rows: {0}")]
    Write(#[from] ParquetError),
    #[error("can't put the rows together: {0}")]
    Columns(#[from] ArrowError),
}
