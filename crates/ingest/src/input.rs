//! From an uploaded file to UTF-8 text: compression, size limit and encoding.

use std::io::{self, BufRead, BufReader, Read, Seek, SeekFrom};

use encoding_rs::{CoderResult, Decoder, UTF_8, UTF_16BE, UTF_16LE};
use flate2::bufread::MultiGzDecoder;
use zip::ZipArchive;
use zip::result::ZipError;

use crate::Error;

const BUFFER: usize = 256 * 1024;

/// What a file may cost to read. Anything above is refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Limits {
    /// Size after decompression.
    pub bytes: u64,
    /// Levels of nested XML elements.
    pub depth: usize,
    /// One CSV field, XML attribute or XML text.
    pub value_bytes: usize,
}

impl Limits {
    pub const JTL: Self = Self {
        bytes: 20_000_000_000,
        depth: 100,
        value_bytes: 10_000_000,
    };
    pub const JMX: Self = Self {
        bytes: 50_000_000,
        ..Self::JTL
    };
    pub const METRICS: Self = Self {
        bytes: 50 * 1024 * 1024,
        depth: 1,
        value_bytes: 1024 * 1024,
    };
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Compression {
    None,
    Gzip,
    Zip,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Encoding {
    /// A CSV line that isn't valid UTF-8 is read as Windows-1252.
    Utf8,
    Utf16,
    /// Named in the XML declaration.
    Declared(&'static str),
}

/// A file ready to be parsed, starting after its byte order mark.
pub(crate) struct Text<'a> {
    pub reader: Box<dyn BufRead + 'a>,
    pub compression: Compression,
    pub encoding: Encoding,
    /// Always valid UTF-8 when true. CSV may still hold other bytes.
    pub xml: bool,
}

/// Unpacks and decodes `input`, and gives the text to `parse`.
pub(crate) fn open<R: Read + Seek, T>(
    mut input: R,
    limits: &Limits,
    parse: impl FnOnce(Text) -> Result<T, Error>,
) -> Result<T, Error> {
    let mut start = [0; 4];
    let length = read_start(&mut input, &mut start)?;
    input.seek(SeekFrom::Start(0))?;
    match &start[..length] {
        [] => Err(Error::Empty),
        [0x1f, 0x8b, ..] => {
            let unpacked = MultiGzDecoder::new(BufReader::with_capacity(BUFFER, input));
            decode(unpacked, Compression::Gzip, limits, parse)
        }
        [b'P', b'K', 3, 4] | [b'P', b'K', 5, 6] => {
            let mut archive =
                ZipArchive::new(BufReader::new(input)).map_err(|error| from_zip(&error))?;
            let is_file = |index: &usize| match archive.name_for_index(*index) {
                // macOS adds a `__MACOSX` folder with a hidden companion for each file.
                Some(Ok(name)) => !name.ends_with('/') && !name.starts_with("__MACOSX/"),
                _ => true,
            };
            let files: Vec<usize> = (0..archive.len()).filter(is_file).collect();
            let [only] = files[..] else {
                return Err(Error::ArchiveFiles(files.len()));
            };
            let file = archive.by_index(only).map_err(|error| from_zip(&error))?;
            decode(file, Compression::Zip, limits, parse)
        }
        _ => decode(input, Compression::None, limits, parse),
    }
}

fn read_start(input: &mut impl Read, start: &mut [u8]) -> io::Result<usize> {
    let mut length = 0;
    while length < start.len() {
        match input.read(&mut start[length..]) {
            Ok(0) => break,
            Ok(read) => length += read,
            Err(error) if error.kind() == io::ErrorKind::Interrupted => {}
            Err(error) => return Err(error),
        }
    }
    Ok(length)
}

fn from_zip(error: &ZipError) -> Error {
    match error {
        ZipError::Io(error) => Error::Io(error.kind()),
        ZipError::UnsupportedArchive(_) | ZipError::InvalidPassword => Error::ArchiveKind,
        _ => Error::DamagedArchive,
    }
}

fn decode<T>(
    input: impl Read,
    compression: Compression,
    limits: &Limits,
    parse: impl FnOnce(Text) -> Result<T, Error>,
) -> Result<T, Error> {
    let limited = Limited {
        input,
        left: limits.bytes,
        limit: limits.bytes,
        packed: compression != Compression::None,
    };
    let mut reader = BufReader::with_capacity(BUFFER, limited);
    // A decompressor may give very little at first.
    let mut start = vec![0; 1024];
    let length = read_start(&mut reader, &mut start)?;
    start.truncate(length);
    if start.is_empty() {
        return Err(Error::Empty);
    }

    let (mark, encoding) = match start[..] {
        [0xef, 0xbb, 0xbf, ..] => (3, Encoding::Utf8),
        [0xff, 0xfe, ..] => (2, Encoding::Utf16),
        [0xfe, 0xff, ..] => (2, Encoding::Utf16),
        // UTF-16 without a mark: the first character is ASCII in any file we read.
        [0, second, ..] | [second, 0, ..] if second != 0 => (0, Encoding::Utf16),
        _ => (0, Encoding::Utf8),
    };
    let big_endian = matches!(start[..], [0xfe, 0xff, ..] | [0, _, ..]);
    let decoder = match encoding {
        Encoding::Utf16 if big_endian => UTF_16BE,
        Encoding::Utf16 => UTF_16LE,
        _ => UTF_8,
    };
    let (sample, _) = decoder.decode_without_bom_handling(&start[mark..]);
    if sample.contains('\0') {
        return Err(Error::NotText);
    }
    let xml = sample.trim_start().starts_with('<');
    // A file saved again as UTF-8 can still say UTF-16. We just read it, so it isn't.
    let declared = xml
        .then(|| declared(&sample))
        .flatten()
        .filter(|declared| *declared != UTF_16LE && *declared != UTF_16BE);
    let (decoder, encoding) = match declared {
        Some(declared) if encoding == Encoding::Utf8 && declared != UTF_8 => {
            (declared, Encoding::Declared(declared.name()))
        }
        _ => (decoder, encoding),
    };

    start.drain(..mark);
    let whole = io::Cursor::new(start).chain(reader);
    let reader: Box<dyn BufRead> = if xml || encoding == Encoding::Utf16 {
        Box::new(Transcoder {
            input: whole,
            decoder: decoder.new_decoder_without_bom_handling(),
            text: Vec::new(),
            at: 0,
            done: false,
        })
    } else {
        Box::new(whole)
    };
    parse(Text {
        reader,
        compression,
        encoding,
        xml,
    })
}

/// The encoding named in an XML declaration.
fn declared(start: &str) -> Option<&'static encoding_rs::Encoding> {
    let declaration = start
        .trim_start()
        .strip_prefix("<?xml")?
        .split("?>")
        .next()?;
    let value = declaration
        .split_once("encoding")?
        .1
        .split(['"', '\''])
        .nth(1)?;
    encoding_rs::Encoding::for_label(value.as_bytes())
}

/// Refuses to give more than `limit` bytes.
struct Limited<R> {
    input: R,
    left: u64,
    limit: u64,
    packed: bool,
}

impl<R: Read> Read for Limited<R> {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        if buffer.is_empty() {
            return Ok(0);
        }
        let read = self.input.read(buffer).map_err(|error| {
            if self.packed && error.kind() != io::ErrorKind::Interrupted {
                io::Error::other(Error::DamagedArchive)
            } else {
                error
            }
        })?;
        match self.left.checked_sub(read as u64) {
            Some(left) => {
                self.left = left;
                Ok(read)
            }
            None => Err(io::Error::other(Error::TooLarge { limit: self.limit })),
        }
    }
}

/// Turns any encoding into UTF-8. Bytes that mean nothing become the replacement character.
struct Transcoder<R> {
    input: R,
    decoder: Decoder,
    text: Vec<u8>,
    at: usize,
    done: bool,
}

impl<R: BufRead> BufRead for Transcoder<R> {
    fn fill_buf(&mut self) -> io::Result<&[u8]> {
        while self.at == self.text.len() && !self.done {
            let source = self.input.fill_buf()?;
            let last = source.is_empty();
            self.text.resize(BUFFER, 0);
            let (result, read, written, _) =
                self.decoder.decode_to_utf8(source, &mut self.text, last);
            self.input.consume(read);
            self.text.truncate(written);
            self.at = 0;
            self.done = last && result == CoderResult::InputEmpty;
        }
        Ok(&self.text[self.at..])
    }

    fn consume(&mut self, amount: usize) {
        self.at += amount;
    }
}

impl<R: BufRead> Read for Transcoder<R> {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        let mut text = self.fill_buf()?;
        let read = text.read(buffer)?;
        self.consume(read);
        Ok(read)
    }
}
