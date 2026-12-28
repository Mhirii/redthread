//! The counting tool reads files that can be a client's, so nothing of them may be printed.

mod common;

#[path = "../examples/count/report.rs"]
mod report;

use std::io::Write as _;
use std::path::PathBuf;

use common::*;

/// Files where every text that a person chose holds `mark`.
fn folder(mark: &str) -> std::io::Result<PathBuf> {
    let folder =
        std::env::temp_dir().join(format!("redthread-count-{}-{mark}", std::process::id()));
    let inside = folder.join(format!("{mark} folder"));
    std::fs::create_dir_all(&inside)?;
    let write =
        |name: &str, content: &str| std::fs::write(inside.join(format!("{mark}-{name}")), content);
    let zip = |name: &str, files: &[(&str, &str)]| {
        let file = std::fs::File::create(inside.join(format!("{mark}-{name}")))?;
        let mut zip = zip::ZipWriter::new(file);
        for (name, content) in files {
            let options = zip::write::SimpleFileOptions::default();
            zip.start_file(format!("{mark}/{name}"), options)?;
            zip.write_all(content.as_bytes())?;
        }
        zip.finish()?;
        std::io::Result::Ok(())
    };

    let sampler = |name: &str| {
        let properties = format!(
            "<stringProp name=\"HTTPSampler.domain\">{mark}.example.test</stringProp><stringProp name=\"{mark}\">{mark}</stringProp>"
        );
        element("HTTPSamplerProxy", name, &properties, &[])
    };
    let threads = format!("<stringProp name=\"ThreadGroup.num_threads\">${{{mark}}}</stringProp>");
    let plan = format!(
        "<jmeterTestPlan><hashTree>{}</hashTree></jmeterTestPlan>",
        element(
            "TestPlan",
            mark,
            "",
            &[element(
                "ThreadGroup",
                mark,
                &threads,
                &[
                    transaction(
                        &format!("T {mark}"),
                        &[
                            sampler(&format!("GET {mark}")),
                            sampler(&format!("GET {mark}"))
                        ]
                    ),
                    sampler(&format!("Item {mark} ${{{mark}}}")),
                    element("!HTTPSamplerProxy", &format!("old {mark}"), "", &[]),
                    element(&format!("com.{mark}.{mark}Sampler"), mark, "", &[]),
                    element(&format!("{mark}Assertion"), mark, "", &[]),
                    module(mark, &[mark, mark, "nowhere"]),
                    include(mark, &format!("{mark}.jmx")),
                ]
            )]
        )
    );
    write("a.jmx", &plan)?;
    write("broken.jmx", &format!("<jmeterTestPlan><hashTree><{mark}"))?;
    write("no.jmx", &format!("<{mark}/>"))?;
    let thread = format!("{mark} 1-1");
    let labels = ["GET", "T:T", "Item 1", "old", "zzz"].map(|start| match start {
        "Item 1" => format!("Item {mark} 1"),
        start => format!("{start} {mark}"),
    });
    let mut lines: Vec<Line> = labels
        .iter()
        .map(|label| (0, 5, label.as_str(), thread.as_str()))
        .collect();
    let stranger = format!("{mark} stranger");
    lines.push((0, 5, labels[0].as_str(), stranger.as_str()));
    let results = csv(&lines);
    write("a.jtl", &results)?;
    write("broken.jtl", &format!("{results}{mark}\n{mark},{mark}\n"))?;
    write(
        "column.jtl",
        &format!("timeStamp,elapsed,{mark},success\n1770000000000,5,{mark},true\n"),
    )?;
    write("no.jtl", &format!("{mark}\n{mark} {mark}\n"))?;
    write("empty.JTL", "")?;
    write("doctype.jtl", &format!("<!DOCTYPE {mark}><testResults/>"))?;
    write("notes.txt", mark)?;
    zip("one.zip", &[("a.jtl", &results)])?;
    zip("other.zip", &[("a.txt", mark)])?;
    zip("two.zip", &[("a.jtl", &results), ("b.jtl", &results)])?;
    write("damaged.zip", mark)?;
    Ok(folder)
}

fn printed(mark: &str) -> std::io::Result<String> {
    let folder = folder(mark)?;
    let mut out = Vec::new();
    report::write(&folder, &mut out)?;
    std::fs::remove_dir_all(folder)?;
    Ok(String::from_utf8_lossy(&out).into_owned())
}

#[test]
fn it_prints_nothing_from_the_files() {
    let one = printed("qzxjk").unwrap();
    assert!(!one.to_lowercase().contains("qzxjk"), "{one}");
    // Whatever the texts are, the report is the same.
    assert_eq!(one, printed("vwfgy").unwrap());
    // Three requests, a transaction, one switched off, one of a plugin, and a stranger.
    for line in [
        "7 JTL and 3 JMX, some of them in ZIP files: 1 ZIP read, 3 skipped. 1 other files not opened.",
        "matched 2, guessed 1, unmatched 3.",
        "Unmatched rows: {UnknownGroup: 1, Disabled: 1, UnknownName: 1}.",
        "What unknown names look like: NameAndMore 1 in 1 rows",
        "Fits JMX 1 best.",
    ] {
        assert!(one.contains(line), "{line}\n{one}");
    }
}
