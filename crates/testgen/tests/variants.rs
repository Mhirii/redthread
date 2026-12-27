use std::io::Read;

use redthread_testgen::{
    Encoding, Layout, Packing, Scenario, Time, Variant, elements, generate, results,
};

const SCENARIO: Scenario = Scenario::LoginCascade;

fn written(variant: &Variant) -> Vec<u8> {
    results(SCENARIO, 1, variant).expect("writes")
}

fn labels(csv: &[u8]) -> Vec<String> {
    csv::Reader::from_reader(csv)
        .records()
        .map(|record| record.expect("record")[2].to_owned())
        .collect()
}

/// Whether `label` fits `pattern`, where `${name}` stands for any text.
fn fits(pattern: &str, label: &str) -> bool {
    match pattern.split_once("${") {
        None => pattern == label,
        Some((head, rest)) => {
            let tail = rest.split_once('}').expect("closed").1;
            label.strip_prefix(head).is_some_and(|label| {
                (0..=label.len())
                    .filter(|at| label.is_char_boundary(*at))
                    .any(|at| fits(tail, &label[at..]))
            })
        }
    }
}

#[test]
fn the_default_variant_is_what_generate_writes() {
    let dataset = generate(SCENARIO, 1).expect("generates");
    assert_eq!(written(&Variant::default()), dataset.results);
}

#[test]
fn every_row_has_an_element_that_its_label_fits() {
    let elements = elements(SCENARIO, 1).expect("elements");
    let labels = labels(&written(&Variant::default()));
    assert_eq!(elements.len(), labels.len());
    for (element, label) in elements.iter().zip(&labels) {
        let name = element.rsplit(" > ").next().expect("name");
        assert!(fits(name, label), "{element}: {label}");
    }
}

#[test]
fn without_subresults_only_the_rows_under_a_parent_sample_go() {
    let expected: Vec<String> = elements(SCENARIO, 1)
        .expect("elements")
        .into_iter()
        .zip(labels(&written(&Variant::default())))
        .filter(|(element, _)| !element.contains(" > T03_My account > "))
        .map(|(_, label)| label)
        .collect();
    let kept = written(&Variant {
        subresults: false,
        ..Variant::default()
    });
    assert_eq!(labels(&kept), expected);
}

#[test]
fn xml_nests_the_requests_under_a_parent_sample() {
    let xml = |subresults| {
        let bytes = written(&Variant {
            layout: Layout::Xml,
            subresults,
            ..Variant::default()
        });
        String::from_utf8(bytes).expect("UTF-8")
    };
    let rows = labels(&written(&Variant::default())).len();
    let samples = |text: &str| text.matches(" lb=\"").count();
    let nested = |text: &str| {
        text.lines()
            .filter(|line| line.starts_with("  <httpSample "))
            .count()
    };
    let whole = xml(true);
    assert_eq!(samples(&whole), rows);
    assert!(nested(&whole) > 0);
    assert_eq!(nested(&xml(false)), 0);
    assert_eq!(samples(&xml(false)), rows - nested(&whole));
}

#[test]
fn columns_can_be_left_out_and_labels_renamed() {
    let csv = written(&Variant {
        layout: Layout::Csv {
            delimiter: b';',
            header: true,
        },
        time: Time::Text {
            format: "%Y/%m/%d %H:%M:%S%.3f",
            offset: jiff::tz::Offset::constant(2),
        },
        without: vec!["URL", "Connect"],
        rename: Some(("Get product", "Größe wählen")),
        ..Variant::default()
    });
    let text = String::from_utf8(csv).expect("UTF-8");
    let mut lines = text.lines();
    let header = lines.next().expect("header");
    assert!(!header.contains("URL") && !header.contains("Connect"));
    assert!(lines.next().expect("row").starts_with("2026/03/03 11:00:"));
    assert!(text.contains(";Größe wählen "));
}

#[test]
fn encodings_and_packings_hold_the_same_text() {
    let rename = Some(("Get product", "Größe wählen"));
    let written = |encoding, packing| {
        written(&Variant {
            encoding,
            packing,
            rename,
            ..Variant::default()
        })
    };
    let plain = written(Encoding::Utf8, Packing::None);
    let text = std::str::from_utf8(&plain).expect("UTF-8");
    for (encoding, decoder) in [
        (Encoding::Utf8WithMark, encoding_rs::UTF_8),
        (Encoding::Utf16Le, encoding_rs::UTF_16LE),
        (Encoding::Utf16Be, encoding_rs::UTF_16BE),
        (Encoding::Windows1252, encoding_rs::WINDOWS_1252),
    ] {
        let bytes = written(encoding, Packing::None);
        assert_ne!(bytes, plain);
        assert_eq!(decoder.decode(&bytes).0, text, "{encoding:?}");
    }

    let mut unpacked = Vec::new();
    flate2::read::GzDecoder::new(written(Encoding::Utf8, Packing::Gzip).as_slice())
        .read_to_end(&mut unpacked)
        .expect("gzip");
    assert_eq!(unpacked, plain);

    let zip = std::io::Cursor::new(written(Encoding::Utf8, Packing::Zip));
    let mut archive = zip::ZipArchive::new(zip).expect("ZIP");
    assert_eq!(archive.len(), 1);
    unpacked.clear();
    archive
        .by_index(0)
        .expect("file")
        .read_to_end(&mut unpacked)
        .expect("unpacks");
    assert_eq!(unpacked, plain);
}
