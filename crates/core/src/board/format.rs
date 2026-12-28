//! How a record is stored: one line of JSON. Stored records are never rewritten.

use serde::Deserialize;

use super::{FORMAT, OpRecord};

#[derive(Debug, thiserror::Error)]
pub enum ReadError {
    #[error("this record has format {0}, and this server only knows up to {FORMAT}: update it")]
    Newer(u32),
    #[error("this isn't a record")]
    Unreadable(#[from] serde_json::Error),
}

pub fn write_record(record: &OpRecord) -> Result<String, serde_json::Error> {
    serde_json::to_string(record)
}

/// Older records are brought to the current format here. Format 2 only added the link `needs`,
/// format 3 fields of a symptom, format 4 what the board keeps about an AI, format 5 the fixed
/// sentence of a paragraph, and format 6 the error codes of a symptom. The fields are empty in older records. Before format 5, the scenario of a
/// paragraph was an ID, which is read as a name.
pub fn read_record(text: &str) -> Result<OpRecord, ReadError> {
    #[derive(Deserialize)]
    struct Version {
        format: u32,
    }
    // A newer record may not fit the current types at all, so its version is read first.
    let Version { format } = serde_json::from_str(text)?;
    if format > FORMAT {
        return Err(ReadError::Newer(format));
    }
    let mut record: OpRecord = serde_json::from_str(text)?;
    record.format = FORMAT;
    Ok(record)
}
