use crate::jtl::Column;

/// What stopped a file from being read, where, and how to fix it. Messages never quote the file,
/// because they end up in logs.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum Error {
    #[error("the file can't be read: {0}. Try again, or export it again")]
    Io(std::io::ErrorKind),
    #[error("the file is empty")]
    Empty,
    #[error(
        "the file isn't text. Give the JTL or JMX itself, or a gzip or ZIP file with only that file in it"
    )]
    NotText,
    #[error("the compressed file is damaged. Compress it again")]
    DamagedArchive,
    #[error("the ZIP file holds {0} files. Make one with a single file in it")]
    ArchiveFiles(usize),
    #[error(
        "the ZIP file has a password or an unusual compression. Make a normal one without a password"
    )]
    ArchiveKind,
    #[error("the file is larger than {limit} bytes once unpacked. Split it, or raise the limit")]
    TooLarge { limit: u64 },
    #[error("line {line}: a DOCTYPE isn't allowed. JMeter never writes one, so remove it")]
    Doctype { line: u64 },
    #[error("line {line}: elements are nested deeper than {limit} levels. No real test needs that")]
    TooDeep { line: u64, limit: usize },
    #[error("the file has more than {limit} elements. No real test needs that")]
    TooManyElements { limit: usize },
    #[error(
        "line {line}: a value, or a sample with everything inside it, is longer than {limit} bytes. Save the results without response data, or raise the limit"
    )]
    ValueTooLong { line: u64, limit: usize },
    #[error("line {line}: the XML is broken. Save the file again from JMeter")]
    BrokenXml { line: u64 },
    #[error("line {line}: this isn't a JMeter test plan. Give the .jmx file that JMeter saves")]
    NotAJmx { line: u64 },
    #[error(
        "line {line}: these aren't JMeter results. Give the .jtl file that JMeter writes, as CSV or XML"
    )]
    NotAJtl { line: u64 },
    #[error("this isn't a log of JMeter. Give the jmeter.log or jmeter-server.log that it writes")]
    NotALog,
    #[error("line {line}: the `{column}` column is missing or can't be recognised. Set {setting}=true in JMeter and run the test again", setting = column.setting())]
    MissingColumn { line: u64, column: Column },
    #[error(
        "line {line}: the time isn't in a known format. Use JMeter's default, jmeter.save.saveservice.timestamp_format=ms"
    )]
    UnknownTime { line: u64 },
    #[error(
        "line {line}: the order of day, month and year in the dates isn't clear. Say which one it is"
    )]
    AmbiguousDate { line: u64 },
    #[error(
        "line {line}: this line stands for several requests, so times and percentiles would be wrong. Run the test again with mode=StrippedBatch"
    )]
    Averages { line: u64 },
    #[error(
        "{broken} of {total} lines are broken, more than 1%, first on line {first}. The results would mislead. Export the file again, or choose to continue without those lines"
    )]
    TooManyBroken { broken: u64, total: u64, first: u64 },
    #[error("no column holds times. Export the metrics with the time in the first column")]
    NoTimes,
    #[error("no column holds numbers. Export the metrics with one column for each")]
    NoNumbers,
    #[error("the file has more than {limit} series. Show fewer in the panel, and export it again")]
    TooManySeries { limit: usize },
    #[error("these are the results of JMeter. Give the file a name that ends in .jtl")]
    JmeterResults,
}

impl From<std::io::Error> for Error {
    fn from(error: std::io::Error) -> Self {
        // Our own readers carry their error through `std::io`.
        match error
            .get_ref()
            .and_then(|inner| inner.downcast_ref::<Error>())
        {
            Some(inner) => inner.clone(),
            None => Self::Io(error.kind()),
        }
    }
}
