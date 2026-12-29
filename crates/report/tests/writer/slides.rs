//! The PowerPoint file, read back.

use std::collections::{BTreeMap, BTreeSet};
use std::io::{Cursor, Read};

use jiff::tz::TimeZone;
use quick_xml::events::Event;
use redthread_core::ReportVersion::{Client, Internal};
use redthread_core::*;
use redthread_report::{Facts, Picture, ReportRun, RunFacts, Sight, screenshots, slides, write};
use zip::ZipArchive;

use crate::help::*;

type Parts = BTreeMap<String, Vec<u8>>;

fn deck(
    name: &str,
    sight: &Sight,
    runs: &[ReportRun],
    pictures: BTreeMap<NodeId, Picture>,
) -> Parts {
    let zone = TimeZone::get("Europe/Zurich").unwrap();
    let limits = limits();
    let facts = Facts {
        project: "Web shop",
        campaign: "Checkout Q3",
        sight,
        runs,
        limits: Some(&limits),
        calculation: 5,
        zone: &zone,
    };
    let report = write(&facts, &words());
    let bytes = slides(&report, &facts, pictures, &words()).unwrap();
    // `KEEP_SLIDES=<folder> cargo test -p redthread-report` leaves them there for a look.
    if let Some(folder) = std::env::var_os("KEEP_SLIDES") {
        let path = std::path::Path::new(&folder).join(format!("{name}.pptx"));
        std::fs::write(path, &bytes).unwrap();
    }
    let mut zip = ZipArchive::new(Cursor::new(bytes)).unwrap();
    let mut parts = Parts::new();
    for at in 0..zip.len() {
        let mut part = zip.by_index(at).unwrap();
        let mut bytes = Vec::new();
        part.read_to_end(&mut bytes).unwrap();
        parts.insert(part.name().unwrap().into_owned(), bytes);
    }
    parts
}

fn xml<'a>(parts: &'a Parts, name: &str) -> &'a str {
    std::str::from_utf8(&parts[name]).unwrap()
}

/// The text of each paragraph.
fn paragraphs(xml: &str) -> Vec<String> {
    let mut reader = quick_xml::Reader::from_str(xml);
    let mut all = Vec::new();
    let mut is_text = false;
    loop {
        match reader.read_event().unwrap() {
            Event::Start(tag) if tag.name().as_ref() == "a:p" => all.push(String::new()),
            Event::Start(tag) => is_text = tag.name().as_ref() == "a:t",
            Event::End(_) => is_text = false,
            Event::Text(text) if is_text => {
                all.last_mut().unwrap().push_str(&text);
            }
            Event::GeneralRef(name) if is_text => {
                let c = match name.as_ref() {
                    "amp" => '&',
                    "lt" => '<',
                    "gt" => '>',
                    "quot" => '"',
                    other => panic!("{other:?}"),
                };
                all.last_mut().unwrap().push(c);
            }
            Event::Eof => break,
            _ => {}
        }
    }
    all.retain(|it| !it.is_empty());
    all
}

/// The paragraphs of each slide, in their order.
fn said(parts: &Parts) -> Vec<Vec<String>> {
    let names = (1..).map(|number| format!("ppt/slides/slide{number}.xml"));
    let names = names.take_while(|it| parts.contains_key(it));
    names.map(|it| paragraphs(xml(parts, &it))).collect()
}

/// Each run with 20 minutes of measurements.
fn with_points(mut runs: Vec<ReportRun>) -> Vec<ReportRun> {
    for run in &mut runs {
        let start = run.result.phases[0].phase.window.start().as_millis();
        let point = |it: u64| ScenarioPoint {
            at: Timestamp::from_millis(start + i64::try_from(it).unwrap() * 10_000),
            users: Some((it * 7).min(200)),
            average: Some(Millis(if (48..78).contains(&it) {
                4_200
            } else {
                800 + it * 5
            })),
            samples: 100,
            failures: 0,
        };
        let result = &mut run.result;
        let totals = |samples: u64, failures, average: u64| Totals {
            samples,
            failures,
            average: Millis(average),
            p90: Millis(average * 18 / 10),
            p95: Millis(average * 22 / 10),
            p99: Millis(average * 3),
        };
        let verdicts = result.judged.iter().flat_map(|it| &it.verdicts.verdicts);
        let broken = verdicts.filter(|it| it.run.outcome == Outcome::Broken);
        let broken: Vec<_> = broken
            .map(|it| (SampleOf::Element(it.element), it.limit))
            .collect();
        let rows = result.figures.iter().map(|it| ScenarioRow {
            of: it.of.clone(),
            kind: it.kind,
            totals: totals(it.samples, it.failures, it.total.0 / it.samples),
            broke: broken
                .iter()
                .filter(|(of, _)| *of == it.of)
                .map(|it| it.1)
                .collect(),
        });
        let rows: Vec<_> = rows.collect();
        let actions = rows.iter().filter(|it| it.kind == SampleKind::UserAction);
        let (samples, failures) = actions.fold((0, 0), |sum, it| {
            (sum.0 + it.totals.samples, sum.1 + it.totals.failures)
        });
        result.scenarios = vec![Scenario {
            name: None,
            actions: 0,
            share: None,
            points: (0..120).map(point).collect(),
            all: Some(totals(samples, failures, 1_000)),
            rows,
        }];
    }
    runs
}

fn screenshot() -> Picture {
    let png = [
        b"\x89PNG\r\n\x1a\n\0\0\0\x0dIHDR".as_slice(),
        &1_600_u32.to_be_bytes(),
        &900_u32.to_be_bytes(),
    ];
    Picture::read(png.concat()).unwrap()
}

/// Every reference leads to a part, and every part is sound.
fn check(parts: &Parts) {
    for (name, bytes) in parts {
        if name.ends_with(".png") {
            continue;
        }
        let text = std::str::from_utf8(bytes).unwrap();
        let mut reader = quick_xml::Reader::from_str(text);
        reader.config_mut().check_end_names = true;
        while reader.read_event().unwrap() != Event::Eof {}
        if let Some((folder, own)) = name.split_once("_rels/") {
            let owner = format!("{folder}{}", own.trim_end_matches(".rels"));
            assert!(folder.is_empty() || parts.contains_key(&owner), "{owner}");
            for target in text.split("Target=\"").skip(1) {
                let target = target.split('"').next().unwrap();
                let path = match target.strip_prefix("../") {
                    Some(rest) => format!("ppt/{rest}"),
                    None => format!("{folder}{target}"),
                };
                assert!(parts.contains_key(&path), "{path} of {name}");
            }
        }
    }
    let types = xml(parts, "[Content_Types].xml");
    for part in types.split("PartName=\"/").skip(1) {
        assert!(parts.contains_key(part.split('"').next().unwrap()));
    }
}

#[test]
fn every_sentence_of_the_report_is_on_a_slide() {
    let desk = login_cascade();
    let sight = desk.sight(Internal, &CHAIN);
    let runs = with_points(runs(true));
    let parts = deck("internal", &sight, &runs, BTreeMap::new());
    check(&parts);
    let slides = said(&parts);
    let titles: Vec<&str> = slides.iter().map(|it| it[0].as_str()).collect();
    assert_eq!(
        titles,
        [
            "Checkout Q3",
            "Summary",
            "How we tested",
            "Run 1",
            "Run 1 (2)",
            "Load test",
            "Load test (2)",
            "1. The index on sessions is missing",
            "1. Add the index",
        ]
    );
    assert!(slides[0].contains(&"Internal version".to_owned()));
    // The verdict stands below the chart, and only there.
    let verdict = |slide: usize| slides[slide].contains(&"Limits not met.".to_owned());
    assert!(verdict(5) && !verdict(6));
    let all: BTreeSet<&str> = slides.iter().flatten().map(String::as_str).collect();
    for section in report(&sight, &runs, Some(&limits())).sections {
        for line in section.sentences.iter().flat_map(|it| it.text.lines()) {
            assert!(all.contains(line), "{line} in {all:?}");
        }
    }
    // The finding has no screenshot, so it shows its run.
    assert!(parts.contains_key("ppt/charts/chart8.xml"));
    assert!(all.contains("Load test. It began at 10:08."));
    // Below the chart of each run.
    assert!(slides[3].contains(&"Limits met.".to_owned()));
    assert!(slides[5].contains(&"Limits not met.".to_owned()));
    // Over the limit, so red and bold.
    let table = xml(&parts, "ppt/slides/slide7.xml");
    let (before, _) = table.split_once("<a:t>20.0</a:t>").unwrap();
    assert!(before.ends_with(
        "b=\"1\" dirty=\"0\"><a:solidFill><a:schemeClr val=\"accent3\"/></a:solidFill></a:rPr>"
    ));
}

#[test]
fn a_client_gets_no_slide_with_more_than_the_file_says() {
    let mut desk = login_cascade();
    for id in [SYMPTOM, CAUSE] {
        desk.publish(node(id));
    }
    let sight = desk.sight(Client, &[(CAUSE, SYMPTOM, 0)]);
    let runs = with_points(runs(true));
    let parts = deck("client", &sight, &runs, BTreeMap::new());
    check(&parts);
    let text = file(&sight, &runs, Some(&limits()), Client);
    let numbers = |text: &str| -> Vec<f64> {
        let words = text.split(|c: char| !c.is_ascii_digit() && !matches!(c, '.' | ','));
        let words = words.map(|it| it.trim_matches(['.', ',']).replace(',', ""));
        words.filter_map(|it| it.parse().ok()).collect()
    };
    let known = numbers(&text);
    for (number, slide) in said(&parts).iter().enumerate() {
        for line in slide {
            for hidden in ["pool", "waits", "Add the index", "nternal"] {
                assert!(!line.contains(hidden), "{hidden} in {line}");
            }
            // One of the big numbers has fewer digits than its sentence.
            for one in numbers(line) {
                let is_known = known.iter().any(|it| (it - one).abs() < 0.05);
                assert!(is_known, "{one} on slide {}", number + 1);
            }
        }
    }
}

#[test]
fn a_big_run_with_long_names_stays_inside_its_slides() {
    let mut desk = login_cascade();
    let long = "The connection pool of <orders> & \"payments\" is exhausted. ".repeat(60);
    desk.add(20, &"A very long name ".repeat(11), &long, root_cause());
    desk.act(vec![
        link(20, 20, SYMPTOM, LinkKind::Causes),
        Op::SetCause {
            id: NodeId(20),
            confirmed: true,
        },
    ])
    .unwrap();
    let mut runs = runs(true);
    let load = &mut runs[1].result;
    for at in 0..30 {
        let id = ElementId(200 + at);
        let mut figures = load.figures[0].clone();
        figures.of = SampleOf::Element(id);
        load.figures.push(figures);
        let name = format!("Compare <offer> & \"price\" {at} ")
            .repeat(1 + usize::try_from(at).unwrap() % 9);
        load.elements.push(NamedElement {
            id,
            names: vec!["Shoppers".to_owned(), name],
            is_transaction: true,
        });
    }
    let runs = with_points(runs);
    let sight = desk.sight(
        Internal,
        &[(IDEA, SYMPTOM, 0), (CAUSE, IDEA, 1), (20, SYMPTOM, 0)],
    );
    let parts = deck("big", &sight, &runs, BTreeMap::new());
    check(&parts);
    let slides = said(&parts);
    let written: String = slides.iter().flatten().map(|it| format!("{it} ")).collect();
    assert_eq!(written.matches("<orders> &").count(), 60);

    let mut tables = 0;
    for (name, _) in parts
        .iter()
        .filter(|it| it.0.starts_with("ppt/slides/slide"))
    {
        let slide = xml(&parts, name);
        let numbers = |start: &str, end: &str| -> Vec<u32> {
            let found = slide.split(start).skip(1);
            found
                .map(|it| it.split(end).next().unwrap().parse().unwrap())
                .collect()
        };
        let (tops, heights) = (numbers("\" y=\"", "\""), numbers("\" cy=\"", "\""));
        for (top, height) in tops.iter().zip(heights) {
            assert!(top + height <= 6_400_800, "{name} goes to {}", top + height);
        }
        let rows = slide.matches("<a:tr ").count();
        assert!(rows <= 11, "{rows} rows on {name}");
        tables += usize::from(rows > 0);
    }
    assert_eq!(tables, 3);
    let run = slides.iter().find(|it| {
        it.iter()
            .any(|it| it.contains(" rows are shown, those over a limit first."))
    });
    let run = run.unwrap();
    // The two over a limit come first.
    let login = run.iter().position(|it| it == "Login").unwrap();
    let pay = run.iter().position(|it| it == "Pay").unwrap();
    assert_eq!((login, pay), (login, login + 7));
}

#[test]
fn a_finding_shows_a_screenshot_that_its_reader_may_see() {
    let mut desk = login_cascade();
    let evidence = |file| NodeKind::Evidence {
        run: Some(LOAD),
        time: None,
        content: EvidenceContent::File { file: FileId(file) },
        strokes: Vec::new(),
        body_by: Filled::Person,
    };
    let card = |id, title: &str, file| {
        let mut op = add(id, title, "", evidence(file), Level::Internal);
        if let Op::AddNode { home, .. } = &mut op {
            *home = None;
        }
        op
    };
    desk.act(vec![
        card(30, "The plan of the query", 1),
        card(31, "The login page", 2),
        card(32, "It was fast before", 3),
        link(30, 30, CAUSE, LinkKind::Supports),
        link(31, 31, SYMPTOM, LinkKind::Supports),
        link(32, 32, CAUSE, LinkKind::Contradicts),
    ])
    .unwrap();
    for id in [SYMPTOM, CAUSE, 31] {
        desk.publish(node(id));
    }
    desk.publish(ItemId::Link(LinkId(31)));

    let ours = desk.sight(Internal, &CHAIN);
    let theirs = desk.sight(Client, &[(CAUSE, SYMPTOM, 0)]);
    let cause = NodeId(CAUSE);
    assert_eq!(
        screenshots(&ours),
        [(cause, vec![FileId(1), FileId(2)])].into()
    );
    // The board tells a client that there is a screenshot, but not which.
    assert_eq!(screenshots(&theirs), BTreeMap::new());

    let parts = deck(
        "picture",
        &ours,
        &with_points(runs(true)),
        [(cause, screenshot())].into(),
    );
    check(&parts);
    assert!(parts.contains_key("ppt/media/image8.png"));
    assert!(!parts.contains_key("ppt/charts/chart8.xml"));
    let slide = xml(&parts, "ppt/slides/slide8.xml");
    let (_, place) = slide.split_once("<p:pic>").unwrap();
    let side = |name: &str| -> f64 {
        let (_, rest) = place.split_once(&format!("{name}=\"")).unwrap();
        rest.split('"').next().unwrap().parse().unwrap()
    };
    assert!((side("cx") / side("cy") - 16.0 / 9.0).abs() < 0.01);
    assert!(!slide.contains("The login page"));
}

#[test]
fn a_run_of_two_thread_groups_shows_what_broke_in_each() {
    let mut runs = with_points(runs(true));
    let whole = runs[1].result.scenarios[0].clone();
    for (name, from) in [("Buyers", 0), ("Visitors", 2)] {
        runs[1].result.scenarios.push(Scenario {
            name: Some(name.to_owned()),
            rows: whole.rows[from..from + 2].to_vec(),
            ..whole.clone()
        });
    }
    let sight = login_cascade().sight(Internal, &CHAIN);
    let parts = deck("groups", &sight, &runs, BTreeMap::new());
    check(&parts);
    let slides = said(&parts);
    let slide = |title: &str| slides.iter().find(|it| it[0] == title).unwrap();
    let buyers = slide("Load test: Buyers");
    assert!(
        buyers
            .iter()
            .any(|it| it.contains("the error rate of POST /api/session"))
    );
    assert!(buyers.contains(&"20.0".to_owned()));
    assert!(slide("Load test: Visitors").contains(&"Pay".to_owned()));
}

#[test]
fn a_cause_with_only_a_title_has_a_slide() {
    let mut desk = login_cascade();
    desk.add(20, "The cache is off", "", root_cause());
    desk.act(vec![Op::SetCause {
        id: NodeId(20),
        confirmed: true,
    }])
    .unwrap();
    let parts = deck(
        "title",
        &desk.sight(Internal, &CHAIN),
        &runs(true),
        BTreeMap::new(),
    );
    let slides = said(&parts);
    assert!(slides.iter().any(|it| it[0] == "2. The cache is off"));
}

#[test]
fn a_big_zero_is_left_out() {
    let summary = |runs: &[ReportRun]| {
        let sight = login_cascade().sight(Internal, &CHAIN);
        let parts = deck("zero", &sight, runs, BTreeMap::new());
        said(&parts).swap_remove(1)
    };
    let says_failed = |lines: &[String]| {
        let mut lines = lines.iter();
        lines.any(|it| it.starts_with("of requests failed in"))
    };
    let runs = runs(true);
    assert!(says_failed(&summary(&runs)));
    // Nothing failed in the first one.
    assert!(!says_failed(&summary(&runs[..1])));
}

#[test]
fn what_broke_in_several_tests_says_so_and_no_slide_needs_another_file() {
    let desk = Desk::default();
    let sight = desk.sight(Client, &[]);
    let texts = |runs: &[ReportRun]| -> String {
        let slides = said(&deck("several", &sight, runs, BTreeMap::new()));
        slides
            .iter()
            .flatten()
            .map(|it| format!("{it}\n"))
            .collect()
    };
    let all = runs(true);
    let two = texts(&all);
    assert_eq!(two.matches("in at least one test").count(), 2, "{two}");
    assert!(
        two.contains("Times run") && !two.contains("Markdown"),
        "{two}"
    );
    let one = texts(&all[1..]);
    assert!(one.contains(" broke an agreed limit: "), "{one}");
    assert!(!one.contains("in at least one test"));
}

/// How many points at the end have no response time, on the page and on the slide.
fn missing_at_the_end(name: &str, points: Vec<ScenarioPoint>) -> usize {
    let desk = Desk::default();
    let sight = desk.sight(Client, &[]);
    let mut run = with_points(runs(true)).remove(1);
    let last = *points.last().unwrap();
    run.result.scenarios[0].points = points;
    let (runs, limits) = ([run], limits());
    let facts = Facts {
        project: "Web shop",
        campaign: "Checkout Q3",
        sight: &sight,
        runs: &runs,
        limits: Some(&limits),
        calculation: 5,
        zone: &TimeZone::UTC,
    };
    let page = RunFacts::of(&runs[0], &facts, &words()).lines.remove(0);
    let kept = page.points.last().unwrap();
    assert_eq!((kept.samples, kept.failures), (last.samples, last.failures));
    let times = page.points.iter().filter(|it| it.average.is_some()).count();
    let parts = deck(&format!("end-{name}"), &sight, &runs, BTreeMap::new());
    let mut charts = parts.keys().filter(|it| it.starts_with("ppt/charts/chart"));
    let lines = xml(&parts, charts.next().unwrap())
        .split("<c:yVal>")
        .skip(1);
    let lines = lines.map(|it| it.split("</c:yVal>").next().unwrap());
    let lines: Vec<usize> = lines.map(|it| it.matches("<c:pt ").count()).collect();
    // The users stay.
    assert_eq!(lines, [page.points.len(), times]);
    page.points.len() - times
}

/// Slots of 10 s with so many samples and such an average, of which the last one ends so many
/// seconds after the run.
fn slots(after: i64, slots: &[(u64, u64)]) -> Vec<ScenarioPoint> {
    let end = runs(true)[1].result.phases.last().unwrap().phase.window;
    let end = end.end().as_millis() + after * 1_000;
    let start = end - i64::try_from(slots.len()).unwrap() * 10_000;
    let points = (0..)
        .zip(slots)
        .map(|(at, (samples, average))| ScenarioPoint {
            at: Timestamp::from_millis(start + at * 10_000),
            users: Some(200),
            average: Some(Millis(*average)),
            samples: *samples,
            failures: 3,
        });
    points.collect()
}

#[test]
fn the_response_time_ends_before_thin_last_slots() {
    let after_ten = |after, samples: u64, end: &[(u64, u64)]| {
        let mut all = vec![(samples, 1_060); 10];
        all.extend(end);
        slots(after, &all)
    };
    // It stops in the middle of the last slot.
    let stopped = after_ten(6, 140, &[(140, 1_060), (140, 1_060), (130, 1_850)]);
    assert_eq!(missing_at_the_end("stopped", stopped), 1);
    // The slot is over, but little began in it.
    let thin = after_ten(0, 140, &[(140, 1_060), (140, 1_060), (37, 1_850)]);
    assert_eq!(missing_at_the_end("thin", thin), 1);
    // Slow until the end, in a full one.
    let slow = after_ten(0, 140, &[(140, 8_000), (140, 8_000), (120, 9_000)]);
    assert_eq!(missing_at_the_end("slow", slow), 0);
    // Each user finishes its last round, and the line ends at 0.65 s.
    let rounds = after_ten(0, 500, &[(484, 650), (363, 390), (157, 180), (3, 50)]);
    assert_eq!(missing_at_the_end("rounds", rounds), 3);
    // A load that goes down for longer loses no more than that.
    let down = [400, 300, 200, 100, 50, 20].map(|it| (it, 1_060));
    assert_eq!(missing_at_the_end("down", after_ten(0, 500, &down)), 3);
}

#[test]
fn a_short_run_only_loses_a_last_slot_with_less_than_half() {
    let with = |before, last| {
        let mut all = vec![(140, 1_060); 10];
        all.extend([(before, 1_060), (last, 1_060)]);
        slots(0, &all)
    };
    assert_eq!(missing_at_the_end("short", with(140, 80)), 0);
    assert_eq!(missing_at_the_end("short-thin", with(80, 30)), 1);
}

#[test]
fn what_was_found_comes_first_on_the_slide() {
    let sight = login_cascade().sight(Internal, &[(CAUSE, SYMPTOM, 0)]);
    let mut runs = with_points(runs(true));
    let place = |runs: &[ReportRun], start: &str| {
        let slides = said(&deck("first", &sight, runs, BTreeMap::new()));
        assert_eq!(slides[1][0], "Summary");
        slides[1]
            .iter()
            .position(|it| it.starts_with(start))
            .unwrap()
    };
    assert!(place(&runs, "We found 1 cause") < place(&runs, "We ran 2 tests"));
    // Without a server that was reached, there is less to find.
    runs[1].load_generator_decides = true;
    assert!(place(&runs, "Load test: can't be judged") < place(&runs, "We found 1 cause"));
}
