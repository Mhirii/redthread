//! The rows and the needs of a run, read back from their Parquet files. What is expected comes
//! from the JTL itself, and from the element that `testgen` keeps for each row it makes.

use std::collections::{BTreeMap, HashMap};
use std::io::{self, Cursor, Write};

use bytes::Bytes;
use datafusion::arrow::array::RecordBatch;
use datafusion::arrow::compute::cast;
use datafusion::arrow::datatypes::DataType;
use datafusion::arrow::util::display::array_value_to_string;
use datafusion::parquet::arrow::arrow_reader::ParquetRecordBatchReaderBuilder;
use redthread_analysis::{Error, FileRead, RunWriter};
use redthread_ingest::Limits;
use redthread_ingest::jmx::{self, REMOVED};
use redthread_ingest::jtl::Settings;
use redthread_script::{Dependencies, Script};
use redthread_testgen::{Scenario, Twist, elements, generate, twisted};

const SEED: u64 = 3;

const NONE: &str = "none";

type Line = BTreeMap<String, String>;

struct Written {
    rows: Vec<u8>,
    needs: Vec<u8>,
    files: Vec<FileRead>,
}

fn script(jmx: &[u8]) -> Script {
    let jmx = jmx::read(Cursor::new(jmx), &Limits::JMX).expect("the script should be read");
    Script::new(&jmx, &[]).expect("the script should be followed")
}

fn written(script: &Script, results: &[&[u8]]) -> Written {
    let dependencies = Dependencies::new(script);
    let mut writer =
        RunWriter::new(script, &dependencies, Vec::new(), Vec::new()).expect("a new writer");
    let add = |one: &&[u8]| {
        writer
            .add(Cursor::new(*one), &Settings::default())
            .expect("the results should be read")
    };
    let files = results.iter().map(add).collect();
    let (rows, needs) = writer.finish().expect("the files should be written");
    Written { rows, needs, files }
}

/// Every row as text by column, with [`NONE`] where there is nothing. Durations are in
/// milliseconds.
fn read(parquet: &[u8]) -> Vec<Line> {
    let reader = ParquetRecordBatchReaderBuilder::try_new(Bytes::copy_from_slice(parquet))
        .and_then(ParquetRecordBatchReaderBuilder::build)
        .expect("a Parquet file");
    let lines = |batch: RecordBatch| -> Vec<Line> {
        let columns = batch
            .columns()
            .iter()
            .map(|column| match column.data_type() {
                DataType::Duration(_) => cast(column, &DataType::Int64).expect("a number"),
                _ => column.clone(),
            });
        let columns: Vec<_> = columns.collect();
        let line = |row| {
            let schema = batch.schema();
            let names = schema.fields().iter().map(|field| field.name().clone());
            let values = columns.iter().map(|column| {
                if column.is_null(row) {
                    return NONE.to_owned();
                }
                array_value_to_string(column, row).expect("every type can be shown as text")
            });
            names.zip(values).collect()
        };
        (0..batch.num_rows()).map(line).collect()
    };
    reader
        .flat_map(|batch| lines(batch.expect("a readable part")))
        .collect()
}

fn jtl(results: &[u8]) -> Vec<Line> {
    let mut reader = csv::Reader::from_reader(results);
    let lines = reader.deserialize().collect::<Result<_, _>>();
    lines.expect("testgen writes sound CSV")
}

/// Names from the thread group down, by ID.
fn paths(script: &Script) -> HashMap<String, String> {
    let mut paths: HashMap<String, String> = HashMap::new();
    for element in &script.elements {
        let path = match element.parent {
            Some(parent) => format!("{} > {}", paths[&parent.to_string()], element.name),
            None => element.name.clone(),
        };
        paths.insert(element.id.to_string(), path);
    }
    paths
}

fn number(line: &Line, column: &str) -> usize {
    line[column].parse().expect("a number")
}

/// In the order of the JTL.
fn sorted(mut rows: Vec<Line>) -> Vec<Line> {
    rows.sort_by_key(|row| (number(row, "file"), number(row, "row")));
    rows
}

fn every_row(scenario: Scenario) {
    let data = generate(scenario, SEED).expect("a scenario");
    let script = script(&data.script);
    let paths = paths(&script);
    let written = written(&script, &[&data.results]);
    let rows = sorted(read(&written.rows));
    let expected = jtl(&data.results);
    let truth = elements(scenario, SEED).expect("a scenario");
    assert_eq!(rows.len(), expected.len());
    assert_eq!(rows.len(), truth.len());
    assert_eq!(rows.len() as u64, written.files[0].summary.rows);
    for (at, ((row, line), truth)) in rows.iter().zip(&expected).zip(&truth).enumerate() {
        assert_eq!(number(row, "row"), at);
        assert_eq!(number(row, "line"), at + 2, "the first line has the names");
        assert_eq!(row["file"], "0");
        assert_ne!(row["found"], "unmatched");
        assert_eq!(paths[&row["element"]], *truth);
        let message = line["responseMessage"].as_str();
        let kind = if message.starts_with("Number of samples in transaction") {
            "transaction"
        } else if message.is_empty() && line["dataType"].is_empty() {
            // A script that runs inside JMeter.
            "unknown"
        } else {
            "request"
        };
        assert_eq!(row["kind"], kind, "{}", row["label"]);
        let start: jiff::Timestamp = row["start"].parse().expect("a time with its zone");
        assert_eq!(start.as_millisecond().to_string(), line["timeStamp"]);
        for (ours, theirs) in [
            ("label", "label"),
            ("code", "responseCode"),
            ("success", "success"),
            ("thread", "threadName"),
            ("all_threads", "allThreads"),
            ("group_threads", "grpThreads"),
            ("bytes", "bytes"),
            ("elapsed", "elapsed"),
            ("pauses", "IdleTime"),
            ("latency", "Latency"),
            ("connect", "Connect"),
        ] {
            let expected = match line[theirs].as_str() {
                "" => NONE,
                value => value,
            };
            assert_eq!(row[ours], expected, "{ours} of row {at}");
        }
    }
}

#[test]
fn every_row_of_the_clean_run_is_written_once() {
    every_row(Scenario::CleanRun);
}

#[test]
fn every_row_of_the_login_cascade_is_written_once() {
    every_row(Scenario::LoginCascade);
}

/// Worked out from the rows, the dependencies, and the iterations that `testgen` knows.
#[test]
fn needs_hold_the_failed_rows_and_those_that_needed_one() {
    let twist = Twist {
        open_account: true,
        ..Twist::default()
    };
    let (jmx, results, truth) = twisted(Scenario::LoginCascade, SEED, twist).expect("a scenario");
    let script = script(&jmx);
    let dependencies = Dependencies::new(&script).list;
    let written = written(&script, &[&results]);
    let rows = sorted(read(&written.rows));

    let mut runs: HashMap<(&str, u64, &str), usize> = HashMap::new();
    let mut expected = Vec::new();
    let mut fine_after_a_failure = 0;
    let mut two_at_once = 0;
    for (at, row) in rows.iter().enumerate() {
        let (thread, iteration) = (row["thread"].as_str(), truth.iterations[at]);
        let mut failed_rows = Vec::new();
        let mut by = Vec::new();
        for one in &dependencies {
            if one.to.to_string() == row["element"]
                && let Some(&source) = runs.get(&(thread, iteration, &one.from.to_string()))
                && rows[source]["success"] == "false"
            {
                failed_rows.push(source.to_string());
                by.push(one.id.to_string());
            }
        }
        runs.insert((thread, iteration, &row["element"]), at);
        if row["success"] == "true" && by.is_empty() {
            continue;
        }
        fine_after_a_failure += u32::from(row["success"] == "true");
        two_at_once += u32::from(by.len() > 1);
        let mut line: Line = [
            "file", "row", "start", "success", "thread", "element", "code",
        ]
        .map(|column| (column.to_owned(), row[column].clone()))
        .into();
        line.insert("iteration".to_owned(), iteration.to_string());
        line.insert(
            "failed_rows".to_owned(),
            format!("[{}]", failed_rows.join(", ")),
        );
        line.insert("dependencies".to_owned(), format!("[{}]", by.join(", ")));
        expected.push(line);
    }
    assert!(
        fine_after_a_failure > 0,
        "GET /api/me answers without a token"
    );
    assert!(two_at_once > 0, "confirming needs the login and the order");
    let needs = sorted(read(&written.needs));
    for (found, expected) in needs.iter().zip(&expected) {
        assert_eq!(found, expected);
    }
    assert_eq!(needs.len(), expected.len());
}

#[test]
fn rows_say_which_file_they_are_from() {
    let first = generate(Scenario::LoginCascade, SEED).expect("a scenario");
    let second = generate(Scenario::CleanRun, SEED).expect("a scenario");
    let script = script(&first.script);
    let both = written(&script, &[&first.results, &second.results]);
    let with_file = |lines: Vec<Line>, file: &str| -> Vec<Line> {
        let of_file = lines.into_iter().map(|mut line| {
            line.insert("file".to_owned(), file.to_owned());
            line
        });
        of_file.collect()
    };
    let alone = [&first, &second].map(|one| written(&script, &[&one.results]));
    for table in [
        |one: &Written| read(&one.rows),
        |one: &Written| read(&one.needs),
    ] {
        let [first, second] = [&alone[0], &alone[1]].map(table);
        let expected = [with_file(first, "0"), with_file(second, "1")].concat();
        assert_eq!(table(&both), expected);
    }
    let [first, second] = alone.map(|one| one.files);
    assert_eq!(both.files, [first, second].concat());
}

/// Both transactions have this request, and the test ended before theirs did.
#[test]
fn a_guess_at_the_end_of_the_file_is_written_as_one() {
    let user_action = |name: &str| {
        format!(
            r#"<TransactionController testname="{name}" enabled="true"/><hashTree>
              <HTTPSamplerProxy testname="GET /ping" enabled="true"/><hashTree/>
            </hashTree>"#
        )
    };
    let jmx = format!(
        r#"<jmeterTestPlan><hashTree>
          <TestPlan testname="Plan" enabled="true"/><hashTree>
            <ThreadGroup testname="Group" enabled="true"/><hashTree>{}{}</hashTree>
          </hashTree>
        </hashTree></jmeterTestPlan>"#,
        user_action("First"),
        user_action("Second"),
    );
    let results = "timeStamp,elapsed,label,threadName,success\n\
        1772528400000,10,GET /ping,Group 1-1,false\n";
    let script = script(jmx.as_bytes());
    let written = written(&script, &[results.as_bytes()]);
    let rows = read(&written.rows);
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0]["found"], "guessed");
    assert_eq!(
        paths(&script)[&rows[0]["element"]],
        "Group > First > GET /ping"
    );
    let needs = read(&written.needs);
    assert_eq!(needs.len(), 1);
    assert_eq!(needs[0]["element"], rows[0]["element"]);
}

/// One row has an element, one has none, and one has no thread.
#[test]
fn a_token_in_a_label_is_in_no_file() {
    let jmx = r#"<jmeterTestPlan><hashTree>
        <TestPlan testname="Plan" enabled="true"/><hashTree>
          <ThreadGroup testname="Group" enabled="true"/><hashTree>
            <HTTPSamplerProxy testname="GET /search?token=${token}" enabled="true"/><hashTree/>
          </hashTree>
        </hashTree>
      </hashTree></jmeterTestPlan>"#;
    let results = "timeStamp,elapsed,label,responseCode,threadName,success\n\
        1772528400000,10,GET /search?token=planted-1,500,Group 1-1,false\n\
        1772528401000,10,GET /other?token=planted-2,500,Group 1-1,false\n\
        1772528402000,10,GET /search?token=planted-3,200,,true\n";
    let written = written(&script(jmx.as_bytes()), &[results.as_bytes()]);
    let rows = sorted(read(&written.rows));
    let labels: Vec<&str> = rows.iter().map(|row| row["label"].as_str()).collect();
    let search = format!("GET /search?token={REMOVED}");
    let other = format!("GET /other?token={REMOVED}");
    assert_eq!(labels, [&search, &other, &search]);
    let found: Vec<&str> = rows.iter().map(|row| row["found"].as_str()).collect();
    assert_eq!(found, ["matched", "unmatched", "matched"]);
    assert_eq!(rows[1]["element"], NONE);
    assert_eq!(rows[2]["thread"], NONE);
    for unknown in [
        "pauses",
        "all_threads",
        "group_threads",
        "bytes",
        "latency",
        "connect",
    ] {
        assert_eq!(rows[0][unknown], NONE, "{unknown} isn't in the results");
    }
    assert_eq!(read(&written.needs).len(), 1);
    for file in [&written.rows, &written.needs] {
        let planted = file.windows(7).any(|bytes| bytes == b"planted");
        assert!(!planted, "a token is in a file");
    }
}

#[test]
fn what_the_tester_saves_is_written_but_no_credential() {
    let results = "timeStamp,elapsed,label,success,Hostname,authToken,\"pod\",zone\n\
        1772528400000,10,Search,true,load-1,planted-1,app-7f,west\n\
        1772528401000,10,Search,true,load-1,planted-2,,west\n";
    let written = written(
        &script(b"<jmeterTestPlan><hashTree/></jmeterTestPlan>"),
        &[results.as_bytes()],
    );
    let rows = sorted(read(&written.rows));
    let saved = |row: &Line| [row["recorded_as"].clone(), row["recorded"].clone()];
    assert_eq!(saved(&rows[0]), ["pod", "app-7f"]);
    assert_eq!(saved(&rows[1]), [NONE, NONE]);
    let planted = written.rows.windows(7).any(|bytes| bytes == b"planted");
    assert!(!planted, "a token is in the file");
}

/// A disk with room for the start of a file only.
struct Full {
    room: usize,
}

impl Write for Full {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        self.room = (self.room.checked_sub(bytes.len())).ok_or(io::ErrorKind::StorageFull)?;
        Ok(bytes.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

#[test]
fn a_full_disk_is_an_error() {
    let jmx = b"<jmeterTestPlan><hashTree>\
        <TestPlan testname=\"Plan\" enabled=\"true\"/><hashTree/>\
        </hashTree></jmeterTestPlan>";
    let results = String::from("timeStamp,elapsed,label,success\n")
        + &"1772528400000,10,GET /,true\n".repeat(200_000);
    let script = script(jmx);
    let dependencies = Dependencies::new(&script);
    let full = || Full { room: 1_000 };
    let mut writer = RunWriter::new(&script, &dependencies, full(), full()).expect("a new writer");
    let answer = writer.add(Cursor::new(results), &Settings::default());
    assert!(matches!(answer, Err(Error::Write(_))), "{answer:?}");
}
