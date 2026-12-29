//! The active threads of a run, against those in the JTL.

use std::collections::BTreeMap;
use std::fs::File;
use std::io::Cursor;

use redthread_analysis::{Error, Resources, Run, RunWriter};
use redthread_core::{ElementKind, Timestamp};
use redthread_ingest::Limits;
use redthread_ingest::jmx;
use redthread_ingest::jtl::Settings;
use redthread_script::{Dependencies, Script};
use redthread_testgen::{Scenario, generate};
use tempfile::TempDir;

type Threads = BTreeMap<Timestamp, u64>;

/// The highest number in `column` among the rows that end in each 10 s.
fn expected(results: &[u8], group: &str, column: &str) -> Threads {
    let mut threads = Threads::new();
    let mut reader = csv::Reader::from_reader(results);
    for line in reader.deserialize() {
        let line: BTreeMap<String, String> = line.expect("testgen writes sound CSV");
        if !line["threadName"].starts_with(group) {
            continue;
        }
        let number = |column: &str| line[column].parse::<i64>().expect("a number");
        let end = number("timeStamp") + number("elapsed") + number("IdleTime");
        let count = threads
            .entry(Timestamp::from_millis(end - end % 10_000))
            .or_default();
        *count = number(column).unsigned_abs().max(*count);
    }
    threads
}

/// The run of these files, and the folder it needs.
async fn open(
    script: &Script,
    files: &[String],
    resources: &Resources,
) -> Result<(Run, TempDir), Error> {
    let folder = tempfile::tempdir().expect("a folder");
    let create = |name: &str| File::create(folder.path().join(name)).expect("a file");
    let dependencies = Dependencies::new(script);
    let mut writer = RunWriter::new(script, &dependencies, create("rows"), create("needs"))?;
    for results in files {
        writer.add(Cursor::new(results), &Settings::default())?;
    }
    writer.finish()?;
    let run = Run::new(
        script,
        &folder.path().join("rows"),
        folder.path(),
        resources,
    )
    .await?;
    Ok((run, folder))
}

#[tokio::test]
async fn threads_are_those_of_the_results_and_add_up_over_files() {
    let data = generate(Scenario::CleanRun, 3).expect("a scenario");
    let jmx = jmx::read(Cursor::new(&data.script), &Limits::JMX).expect("the script is read");
    let script = Script::new(&jmx, &[]).expect("the script is followed");
    let text = String::from_utf8(data.results.clone()).expect("testgen writes UTF-8");
    let is_request = |line: &&str| !line.contains("Number of samples in transaction");
    let requests: String = text.split_inclusive('\n').filter(is_request).collect();
    for (results, files) in [(&text, 1), (&text, 2), (&requests, 1)] {
        let copies = vec![results.clone(); files];
        let run = open(&script, &copies, &Resources::default()).await;
        let (run, _folder) = run.expect("the run is opened");
        let results = results.as_bytes();

        let times = |threads: Threads| -> Threads {
            let more = threads
                .into_iter()
                .map(|(at, count)| (at, count * files as u64));
            more.collect()
        };
        let all = run.threads(None).await.expect("the threads");
        assert_eq!(all, times(expected(results, "", "allThreads")));
        let is_group = |kind| matches!(kind, ElementKind::ThreadGroup);
        let groups = script.elements.iter().filter(|one| is_group(one.kind));
        let mut seen = 0;
        for group in groups {
            let threads = run.threads(Some(group.id)).await.expect("the threads");
            let expected = expected(results, &group.name, "grpThreads");
            assert_eq!(threads, times(expected), "{}", group.name);
            seen += usize::from(!threads.is_empty());
        }
        assert_eq!(seen, 2, "shoppers and the stock feed");
    }
}

/// JMeter writes the rows of all remote injectors into one file, with their names before those of
/// the threads.
#[tokio::test]
async fn one_file_of_two_injectors_gives_the_threads_of_two_files() {
    let data = [3, 4].map(|seed| generate(Scenario::CleanRun, seed).expect("a scenario"));
    let jmx = jmx::read(Cursor::new(&data[0].script), &Limits::JMX).expect("the script is read");
    let script = Script::new(&jmx, &[]).expect("the script is followed");
    let files = data.map(|data| String::from_utf8(data.results).expect("testgen writes UTF-8"));
    let mut together = csv::Writer::from_writer(Vec::new());
    for (injector, file) in ["load-1", "load-2"].iter().zip(&files) {
        let mut reader = csv::Reader::from_reader(file.as_bytes());
        let header = reader.headers().expect("a header").clone();
        if *injector == "load-1" {
            together.write_record(&header).expect("a line");
        }
        for line in reader.records() {
            let line = line.expect("testgen writes sound CSV");
            let fields = line
                .iter()
                .zip(&header)
                .map(|(field, column)| match column {
                    "threadName" => format!("{injector}-{field}"),
                    _ => field.to_owned(),
                });
            together.write_record(fields).expect("a line");
        }
    }
    let together = String::from_utf8(together.into_inner().expect("all lines")).expect("UTF-8");
    let one = open(&script, &[together], &Resources::default()).await;
    let two = open(&script, &files, &Resources::default()).await;
    let ((one, _first), (two, _second)) = (one.expect("one file"), two.expect("two files"));
    let is_group = |kind| matches!(kind, ElementKind::ThreadGroup);
    let groups = script.elements.iter().filter(|one| is_group(one.kind));
    for group in groups.map(|group| Some(group.id)).chain([None]) {
        let threads = one.threads(group).await.expect("the threads");
        assert!(threads.values().any(|&count| count > 1));
        assert_eq!(threads, two.threads(group).await.expect("the threads"));
    }
}

/// The second file has a sample every 20 s only.
#[tokio::test]
async fn a_quiet_file_still_counts() {
    const JMX: &str = r#"<jmeterTestPlan><hashTree>
      <TestPlan testname="Plan" enabled="true"/><hashTree>
        <ThreadGroup testname="Group" enabled="true"/><hashTree>
          <HTTPSamplerProxy testname="Search" enabled="true"/><hashTree/>
        </hashTree>
      </hashTree>
    </hashTree></jmeterTestPlan>"#;
    const START: i64 = 1_772_528_400_000;
    let jmx = jmx::read(Cursor::new(JMX), &Limits::JMX).expect("the script is read");
    let script = Script::new(&jmx, &[]).expect("the script is followed");
    let file = |users: u64, every: usize, until: i64| {
        let header = "timeStamp,elapsed,label,threadName,success,grpThreads,allThreads\n";
        let line = |after| {
            let start = START + after;
            format!("{start},10,Search,Group 1-1,true,{users},{users}\n")
        };
        let lines = (0..until).step_by(every).map(line);
        header.to_owned() + &lines.collect::<String>()
    };
    let files = [file(50, 1_000, 70_000), file(40, 20_000, 60_000)];
    let run = open(&script, &files, &Resources::default()).await;
    let (run, _folder) = run.expect("the run is opened");
    let group = script.elements[0].id;
    for group in [None, Some(group)] {
        let threads = run.threads(group).await.expect("the threads");
        // The last sample of the second file ends in the fifth bucket.
        let expected = [90, 90, 90, 90, 90, 50, 50];
        assert_eq!(threads.into_values().collect::<Vec<_>>(), expected);
    }
}

#[tokio::test]
async fn more_than_the_limits_allow_is_an_error() {
    let data = generate(Scenario::CleanRun, 3).expect("a scenario");
    let jmx = jmx::read(Cursor::new(&data.script), &Limits::JMX).expect("the script is read");
    let script = Script::new(&jmx, &[]).expect("the script is followed");
    let results = String::from_utf8(data.results).expect("testgen writes UTF-8");
    let small = Resources {
        memory: 100_000,
        ..Resources::default()
    };
    assert!(open(&script, &[results], &small).await.is_err());
}

const THREAD: &str = "threadName";

fn group_of(thread: &str) -> &str {
    thread.rsplit_once(' ').map_or(thread, |(group, _)| group)
}

/// The results of two load generators, with the threads counted again from the rows: those of its
/// own load generator, or in `totals` those of both. A thread is there from its first row to its
/// last. Only the first `percent` of the second one's threads are kept.
fn two_generators(percent: u32, totals: bool) -> (Vec<u8>, String, [String; 2]) {
    type Row = BTreeMap<String, String>;
    let data = [3, 4].map(|seed| generate(Scenario::CleanRun, seed).expect("a scenario"));
    let mut rows: Vec<(usize, i64, Row)> = Vec::new();
    let mut there: BTreeMap<(usize, String), (i64, i64)> = BTreeMap::new();
    for (generator, data) in data.iter().enumerate() {
        let lines = csv::Reader::from_reader(data.results.as_slice()).into_deserialize();
        for line in lines {
            let line: Row = line.expect("testgen writes sound CSV");
            let thread = line[THREAD].clone();
            let number: u32 = thread
                .rsplit('-')
                .next()
                .map_or(0, |one| one.parse().expect("one"));
            let of_group = if thread.contains("Shoppers") { 30 } else { 10 };
            if generator == 1 && number > (of_group * percent / 100).max(1) {
                continue;
            }
            let number = |column: &str| line[column].parse::<i64>().expect("a number");
            let start = number("timeStamp");
            let end = start + number("elapsed") + number("IdleTime");
            let known = there.entry((generator, thread)).or_insert((start, end));
            *known = (known.0.min(start), known.1.max(end));
            rows.push((generator, end, line));
        }
    }
    rows.sort_by_key(|(_, end, _)| *end);
    let columns: Vec<String> = csv::Reader::from_reader(data[0].results.as_slice())
        .headers()
        .map(|header| header.iter().map(str::to_owned).collect())
        .expect("a header");
    let writer = || {
        let mut writer = csv::Writer::from_writer(Vec::new());
        writer.write_record(&columns).expect("a line");
        writer
    };
    let (mut together, mut apart) = (writer(), [writer(), writer()]);
    for (generator, end, mut row) in rows {
        let group = group_of(&row[THREAD]).to_owned();
        let count = |all: bool, group: Option<&str>| {
            let threads = there.iter().filter(|((of, thread), (start, stop))| {
                (all || *of == generator)
                    && group.is_none_or(|group| group_of(thread) == group)
                    && (*start..=*stop).contains(&end)
            });
            threads.count().to_string()
        };
        let write = |to: &mut csv::Writer<Vec<u8>>, row: &mut Row, all| {
            row.insert("allThreads".to_owned(), count(all, None));
            row.insert("grpThreads".to_owned(), count(all, Some(&group)));
            to.write_record(columns.iter().map(|column| &row[column]))
                .expect("a line");
        };
        write(&mut apart[generator], &mut row, false);
        let name = format!("load-{}-{}", generator + 1, row[THREAD]);
        row.insert(THREAD.to_owned(), name);
        write(&mut together, &mut row, totals);
    }
    let text = |writer: csv::Writer<Vec<u8>>| {
        String::from_utf8(writer.into_inner().expect("all lines")).expect("UTF-8")
    };
    let [first, _] = data;
    (first.script, text(together), apart.map(text))
}

/// All 40 users are there at once, two seconds before the first 10 s end.
#[tokio::test]
async fn totals_are_noticed_when_every_user_starts_at_once() {
    const JMX: &str = r#"<jmeterTestPlan><hashTree>
      <TestPlan testname="Plan" enabled="true"/><hashTree>
        <ThreadGroup testname="Group" enabled="true"/><hashTree>
          <HTTPSamplerProxy testname="Search" enabled="true"/><hashTree/>
        </hashTree>
      </hashTree>
    </hashTree></jmeterTestPlan>"#;
    const START: i64 = 1_772_528_408_000;
    let jmx = jmx::read(Cursor::new(JMX), &Limits::JMX).expect("the script is read");
    let script = Script::new(&jmx, &[]).expect("the script is followed");
    for (says, users) in [(40, 40), (20, 40)] {
        let mut file =
            "timeStamp,elapsed,label,threadName,success,grpThreads,allThreads\n".to_owned();
        for round in 0..30 {
            for thread in 0..40 {
                let (generator, number) = (thread / 20 + 1, thread % 20 + 1);
                let start = START + round * 3_000;
                file += &format!(
                    "{start},3000,Search,load-{generator}-Group 1-{number},true,{says},{says}\n"
                );
            }
        }
        let run = open(&script, &[file], &Resources::default()).await;
        let (run, _folder) = run.expect("the run is opened");
        let threads = run.threads(None).await.expect("the threads");
        assert_eq!(threads.values().max(), Some(&users), "{says}");
    }
}

/// Some tools write the total of all load generators into every row of the merged file.
#[tokio::test]
async fn a_file_that_holds_totals_counts_each_user_once() {
    for (percent, totals) in [(100, true), (100, false), (10, true), (10, false)] {
        let (script, together, apart) = two_generators(percent, totals);
        let jmx = jmx::read(Cursor::new(&script), &Limits::JMX).expect("the script is read");
        let script = Script::new(&jmx, &[]).expect("the script is followed");
        let one = open(&script, &[together], &Resources::default()).await;
        let two = open(&script, &apart, &Resources::default()).await;
        let ((one, _first), (two, _second)) = (one.expect("one file"), two.expect("two files"));
        let is_group = |kind| matches!(kind, ElementKind::ThreadGroup);
        let groups = script.elements.iter().filter(|one| is_group(one.kind));
        for group in groups.map(|group| Some(group.id)).chain([None]) {
            let threads = one.threads(group).await.expect("the threads");
            let expected = two.threads(group).await.expect("the threads");
            let about = format!("{percent}%, totals: {totals}, {group:?}");
            assert_eq!(threads.values().max(), expected.values().max(), "{about}");
            assert!(threads.keys().eq(expected.keys()), "{about}");
            for (at, users) in &threads {
                assert!(
                    users.abs_diff(expected[at]) <= 1,
                    "{about} at {at:?}: {users}, {}",
                    expected[at]
                );
            }
        }
    }
}
