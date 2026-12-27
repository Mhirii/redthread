use std::io::{Cursor, Read};
use std::time::Instant;

use redthread_testgen::hostile;
use redthread_testgen::messy::{Damage, cut_off, damaged};
use redthread_testgen::{Scenario, Variant, results};

fn csv() -> Vec<u8> {
    results(Scenario::CleanRun, 1, &Variant::default()).expect("writes")
}

fn lines(bytes: &[u8]) -> Vec<&str> {
    std::str::from_utf8(bytes).expect("UTF-8").lines().collect()
}

#[test]
fn damaged_lines_are_where_it_says() {
    let whole = csv();
    let before = lines(&whole);
    for damage in [
        Damage::FewerColumns,
        Damage::MoreColumns,
        Damage::BadTime,
        Damage::BadElapsed,
        Damage::BadSuccess,
        Damage::UnclosedQuote,
    ] {
        let (file, numbers) = damaged(&whole, damage, 7);
        let after = lines(&file);
        assert_eq!(after.len(), before.len());
        let changed: Vec<u64> = (0..before.len())
            .filter(|at| before[*at] != after[*at])
            .map(|at| at as u64 + 1)
            .collect();
        assert_eq!(changed, numbers, "{damage:?}");
        assert_eq!(numbers.len(), 7);
        assert!(numbers[0] > 1 && numbers[6] < before.len() as u64);
    }
}

#[test]
fn cut_off_ends_inside_the_last_line() {
    let whole = csv();
    let cut = cut_off(&whole);
    assert!(whole.starts_with(&cut));
    assert!(!cut.ends_with(b"\n"));
    assert_eq!(lines(&cut).len(), lines(&whole).len());
}

/// The bombs are put together by hand, so check that they really unpack.
#[test]
fn hostile_files_are_quick_to_make_and_the_bombs_unpack() {
    let started = Instant::now();
    let files = hostile::files().expect("files");
    // Generous, so a busy machine doesn't fail it.
    assert!(started.elapsed().as_secs() < 5);
    let bytes = |name: &str| {
        let file = files.iter().find(|file| file.name == name).expect("case");
        file.bytes.as_slice()
    };
    let mut unpacked = Vec::new();
    flate2::read::MultiGzDecoder::new(bytes("jmx-gzip-bomb"))
        .read_to_end(&mut unpacked)
        .expect("gzip");
    assert!(unpacked.len() > 60_000_000);

    let mut archive = zip::ZipArchive::new(Cursor::new(bytes("jmx-zip-bomb"))).expect("ZIP");
    let mut from_zip = Vec::new();
    archive
        .by_index(0)
        .expect("file")
        .read_to_end(&mut from_zip)
        .expect("unpacks, with the right checksum");
    assert_eq!(from_zip, unpacked);

    let mut names: Vec<&str> = files.iter().map(|file| file.name).collect();
    names.sort_unstable();
    names.dedup();
    assert_eq!(names.len(), files.len());
}
