//! Columns of the answers to queries.

use datafusion::arrow::array::{AsArray, Int64Array, StringArray, TimestampMillisecondArray};
use datafusion::arrow::compute::cast;
use datafusion::arrow::datatypes::{DataType, Int64Type};
use datafusion::arrow::record_batch::RecordBatch;
use datafusion::common::cast::as_timestamp_millisecond_array;

use crate::Error;

/// Texts of a Parquet file may come back in another form than they were written.
pub(crate) fn texts(batch: &RecordBatch, column: usize) -> Result<StringArray, Error> {
    let texts = cast(batch.column(column), &DataType::Utf8)?;
    Ok(texts.as_string::<i32>().clone())
}

pub(crate) fn integers(batch: &RecordBatch, column: usize) -> Result<Int64Array, Error> {
    let numbers = cast(batch.column(column), &DataType::Int64)?;
    Ok(numbers.as_primitive::<Int64Type>().clone())
}

pub(crate) fn times(
    batch: &RecordBatch,
    column: usize,
) -> Result<TimestampMillisecondArray, Error> {
    Ok(as_timestamp_millisecond_array(batch.column(column))?.clone())
}
