use std::str::FromStr;

/// The size of every part of an upload but the last.
pub const PART_SIZE: u64 = 8 * 1024 * 1024;
/// S3 takes no more parts than this for one file.
pub const MAX_PARTS: u64 = 10_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FileKind {
    Jtl,
    Jmx,
    /// What JMeter wrote about itself. The results of a run don't depend on it.
    Log,
    /// Numbers over time from a monitoring tool. Shown beside the results, and never part of them.
    Metrics,
    /// A screenshot, which a card shows as evidence. It says nothing about the results.
    Picture,
}

impl FileKind {
    /// Reads the kind from a name such as `checkout.jtl` or `checkout.jtl.gz`. Whether the content
    /// agrees is only known once the file is read.
    pub fn of(name: &str) -> Option<Self> {
        let name = name.to_ascii_lowercase();
        let plain = [".gz", ".zip"]
            .into_iter()
            .find_map(|packed| name.strip_suffix(packed))
            .unwrap_or(&name);
        match plain.rsplit_once('.')?.1 {
            "jtl" => Some(Self::Jtl),
            "jmx" => Some(Self::Jmx),
            "log" => Some(Self::Log),
            "csv" => Some(Self::Metrics),
            // Nothing unpacks one before it is shown.
            "png" | "jpg" | "jpeg" | "webp" if plain == name => Some(Self::Picture),
            _ => None,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Jtl => "jtl",
            Self::Jmx => "jmx",
            Self::Log => "log",
            Self::Metrics => "metrics",
            Self::Picture => "picture",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FileState {
    /// Some parts may still be missing.
    Uploading,
    Uploaded,
}

impl FileState {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Uploading => "uploading",
            Self::Uploaded => "uploaded",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
#[error("unknown kind or state of a file")]
pub struct UnknownFileWord;

impl FromStr for FileKind {
    type Err = UnknownFileWord;

    fn from_str(text: &str) -> Result<Self, UnknownFileWord> {
        [
            Self::Jtl,
            Self::Jmx,
            Self::Log,
            Self::Metrics,
            Self::Picture,
        ]
        .into_iter()
        .find(|kind| kind.as_str() == text)
        .ok_or(UnknownFileWord)
    }
}

impl FromStr for FileState {
    type Err = UnknownFileWord;

    fn from_str(text: &str) -> Result<Self, UnknownFileWord> {
        [Self::Uploading, Self::Uploaded]
            .into_iter()
            .find(|state| state.as_str() == text)
            .ok_or(UnknownFileWord)
    }
}

/// How many parts a file of this size has. They are numbered from 1.
pub fn part_count(size: u64) -> u64 {
    size.div_ceil(PART_SIZE)
}

/// How many bytes a part must have. `None` when the file has no such part.
pub fn part_length(size: u64, number: u64) -> Option<u64> {
    let before = number.checked_sub(1)?.checked_mul(PART_SIZE)?;
    let left = size.checked_sub(before).filter(|left| *left > 0)?;
    Some(left.min(PART_SIZE))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_name_tells_the_kind() {
        for name in ["a.jtl", "A.JTL", "a.b.jtl", "a.jtl.gz", "a.jtl.ZIP"] {
            assert_eq!(FileKind::of(name), Some(FileKind::Jtl), "{name}");
        }
        assert_eq!(FileKind::of("plan.jmx"), Some(FileKind::Jmx));
        assert_eq!(FileKind::of("jmeter.log.gz"), Some(FileKind::Log));
        assert_eq!(FileKind::of("cpu.csv.gz"), Some(FileKind::Metrics));
        for name in ["a.png", "A.JPG", "a.jpeg", "a.b.webp"] {
            assert_eq!(FileKind::of(name), Some(FileKind::Picture), "{name}");
        }
        for name in [
            "a.txt",
            "a.zip",
            "a.gz",
            "a.png.gz",
            "a.gif",
            "a.svg",
            "jtl",
            "a.jtl.exe",
            "a.jtl.gz.gz",
            "",
        ] {
            assert_eq!(FileKind::of(name), None, "{name}");
        }
    }

    #[test]
    fn parts_add_up_to_the_file() {
        for size in [
            1,
            PART_SIZE - 1,
            PART_SIZE,
            PART_SIZE + 1,
            5 * PART_SIZE + 7,
        ] {
            let count = part_count(size);
            let total: u64 = (1..=count).map(|n| part_length(size, n).unwrap()).sum();
            assert_eq!(total, size);
            assert_eq!(part_length(size, 0), None);
            assert_eq!(part_length(size, count + 1), None);
        }
        assert_eq!(part_length(1, u64::MAX), None);
        assert_eq!((part_count(0), part_length(0, 1)), (0, None));
    }
}
