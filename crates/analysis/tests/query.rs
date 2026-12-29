//! What a question in SQL may ask, and that it ends at its limits.

use std::fmt::Write;
use std::fs::File;
use std::io::Cursor;
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

use bytes::Bytes;
use datafusion::parquet::arrow::ArrowWriter;
use datafusion::parquet::arrow::arrow_reader::ParquetRecordBatchReaderBuilder;
use redthread_analysis::{
    Answer, Cell, Cut, MAX_BYTES, MAX_ROWS, QueryError, Question, Resources, Run, RunWriter,
    StoredFile, StoredRun, answer,
};
use redthread_core::{TimeWindow, Timestamp};
use redthread_ingest::jmx::Jmx;
use redthread_ingest::jtl::Settings;
use redthread_script::{Dependencies, Script};
use tokio::sync::oneshot;

const START: i64 = 1_772_528_400_000;
/// One a second. More than one group of rows in the file.
const SAMPLES: i64 = 200_000;

struct Stored {
    run: StoredRun,
    /// How many bytes were read of `rows`.
    read: Arc<AtomicU64>,
}

fn stored(path: &Path, read: &Arc<AtomicU64>) -> StoredFile {
    let data = Bytes::from(std::fs::read(path).expect("a file"));
    let read = Arc::clone(read);
    StoredFile {
        size: data.len() as u64,
        read: Arc::new(move |range| {
            read.fetch_add(range.end - range.start, Ordering::Relaxed);
            let [from, to] = [range.start, range.end].map(|at| usize::try_from(at).expect("small"));
            let piece = data.slice(from..to);
            Box::pin(async move { Some(piece) })
        }),
    }
}

async fn run() -> Stored {
    let mut jtl = "timeStamp,elapsed,label,success\n".to_owned();
    for second in 0..SAMPLES {
        let (at, elapsed) = (START + second * 1000, second % 997);
        writeln!(jtl, "{at},{elapsed},Pay {},true", second % 7).expect("a line");
    }
    let script = Script::new(
        &Jmx {
            elements: Vec::new(),
        },
        &[],
    )
    .expect("an empty script");
    let folder = tempfile::tempdir().expect("a folder");
    let path = |name: &str| folder.path().join(name);
    let create = |name: &str| File::create(path(name)).expect("a file");
    let dependencies = Dependencies::new(&script);
    let mut writer =
        RunWriter::new(&script, &dependencies, create("rows"), create("needs")).expect("a writer");
    writer
        .add(Cursor::new(jtl), &Settings::default())
        .expect("the results are read");
    writer.finish().expect("the files are written");
    Run::new(&script, &path("rows"), folder.path(), &Resources::default())
        .await
        .expect("the counts are written");
    let (read, other) = (Arc::default(), Arc::default());
    Stored {
        run: StoredRun {
            rows: stored(&path("rows"), &read),
            needs: stored(&path("needs"), &other),
            counts: stored(&path("counts.parquet"), &other),
        },
        read,
    }
}

fn window(from: i64, to: i64) -> Option<TimeWindow> {
    let at = |second| Timestamp::from_millis(START + second * 1000);
    Some(TimeWindow::new(at(from), at(to)).expect("a window"))
}

async fn ask_with(
    run: &Stored,
    sql: &str,
    window: Option<TimeWindow>,
    resources: Resources,
) -> Result<Answer, QueryError> {
    let question = Question {
        run: run.run.clone(),
        sql: sql.to_owned(),
        window,
    };
    let (tell, told) = oneshot::channel();
    tokio::task::spawn_blocking(move || answer(question, &resources, tell));
    told.await.expect("an answer")
}

async fn ask(run: &Stored, sql: &str, window: Option<TimeWindow>) -> Result<Answer, QueryError> {
    ask_with(run, sql, window, Resources::default()).await
}

fn refusal(answer: Result<Answer, QueryError>) -> String {
    match answer {
        Err(QueryError::Refused(why)) => why.for_the_caller().to_owned(),
        other => panic!("not refused: {other:?}"),
    }
}

#[tokio::test]
async fn a_query_only_reads_its_own_run() {
    let run = run().await;
    let all = window(0, SAMPLES);
    for writes in [
        "INSERT INTO counts SELECT * FROM counts",
        "DELETE FROM counts",
        "UPDATE counts SET samples = 1",
        "DROP TABLE counts",
        "CREATE TABLE mine AS SELECT * FROM counts",
        "CREATE VIEW mine AS SELECT * FROM counts",
        "CREATE EXTERNAL TABLE mine STORED AS PARQUET LOCATION '/etc/hosts'",
        "COPY counts TO '/tmp/counts.parquet'",
        "COPY (SELECT * FROM counts) TO 's3://bucket/counts.parquet'",
        "SET datafusion.catalog.information_schema = true",
        "EXPLAIN SELECT * FROM counts",
        "SHOW TABLES",
    ] {
        let why = refusal(ask(&run, writes, all).await);
        assert!(why.contains("only reads"), "{writes}: {why}");
    }
    for elsewhere in [
        "SELECT * FROM '/etc/hosts'",
        "SELECT * FROM 'run://files/rows'",
        "SELECT * FROM \"https://example.com/rows.parquet\"",
        "SELECT * FROM other.public.rows",
        "SELECT * FROM information_schema.tables",
        "SELECT * FROM generate_series(1, 10)",
        "SELECT * FROM range(1, 10)",
        "SELECT * FROM read_parquet('/etc/hosts')",
        "SELECT (SELECT max(value) FROM generate_series(1, 10)) FROM counts",
        "WITH mine AS (SELECT * FROM elements) SELECT * FROM mine",
    ] {
        let why = refusal(ask(&run, elsewhere, all).await);
        assert!(why.starts_with("There is no table"), "{elsewhere}: {why}");
    }
    let hidden = "WITH new AS (SELECT 1) INSERT INTO counts SELECT * FROM counts";
    refusal(ask(&run, hidden, all).await);
    let endless = "WITH RECURSIVE n AS (SELECT 1 AS i UNION ALL SELECT i + 1 FROM n) \
                   SELECT count(*) FROM n";
    refusal(ask(&run, endless, all).await);
    let why = refusal(ask(&run, "SELECT nothing FROM counts", None).await);
    assert!(why.contains("nothing"), "{why}");
    // An error is logged, and a query never is.
    let wrong = ask(&run, "SELECT secret FROM counts", None).await;
    let error = wrong.expect_err("a wrong query");
    assert!(!format!("{error} {error:?}").contains("secret"));
}

#[tokio::test]
async fn rows_needs_a_window_and_reads_only_that() {
    let run = run().await;
    let count = "SELECT count(*) AS n, min(elapsed) AS least, min(start) AS first FROM rows";
    assert!(refusal(ask(&run, count, None).await).contains("time window"));

    let whole = ask(&run, "SELECT sum(elapsed) FROM rows", window(0, SAMPLES)).await;
    let Cell::Whole(sum) = whole.expect("an answer").rows[0][0] else {
        panic!("not a whole number");
    };
    assert_eq!(sum, (0..SAMPLES).map(|second| second % 997).sum::<i64>());
    let all = run.read.swap(0, Ordering::Relaxed);

    // Both ends included.
    let part = ask(&run, count, window(10, 19)).await.expect("an answer");
    let first = Timestamp::from_millis(START + 10_000);
    assert_eq!(part.columns, ["n", "least", "first"]);
    assert_eq!(
        part.rows,
        [[Cell::Whole(10), Cell::Whole(10), Cell::At(first)]]
    );
    let part = run.read.load(Ordering::Relaxed);
    assert!(part < all, "{part} of {all} bytes were read");

    let samples = ask(&run, "SELECT sum(samples) AS n FROM counts", None).await;
    assert_eq!(samples.expect("an answer").rows, [[Cell::Whole(SAMPLES)]]);
}

#[tokio::test]
async fn rows_from_before_a_tester_could_add_a_column_are_still_read() {
    let mut run = run().await;
    let new = (run.run.rows.read)(0..run.run.rows.size).await;
    let new = ParquetRecordBatchReaderBuilder::try_new(new.expect("the file"));
    let mut old = None;
    for batch in new.and_then(|it| it.build()).expect("a Parquet file") {
        let batch = batch.expect("a readable part");
        let schema = batch.schema();
        let kept =
            (0..batch.num_columns()).filter(|at| !schema.field(*at).name().starts_with("recorded"));
        let kept: Vec<usize> = kept.collect();
        let batch = batch.project(&kept).expect("fewer columns");
        let old = old.get_or_insert_with(|| {
            ArrowWriter::try_new(Vec::new(), batch.schema(), None).expect("a writer")
        });
        old.write(&batch).expect("it is written");
    }
    let old = old.expect("rows").into_inner().expect("a file");
    let folder = tempfile::tempdir().expect("a folder");
    let path = folder.path().join("rows");
    std::fs::write(&path, old).expect("it is written");
    run.run.rows = stored(&path, &run.read);

    let found = ask(&run, "SELECT label, recorded FROM rows", window(0, 0)).await;
    let expected = [Cell::Text("Pay 0".to_owned()), Cell::Nothing];
    assert_eq!(found.expect("an answer").rows, [expected]);
}

#[tokio::test]
async fn a_long_answer_is_cut_and_says_so() {
    let run = run().await;
    let sql = "SELECT start FROM rows ORDER BY start LIMIT";
    let all = window(0, SAMPLES);
    let exact = ask(&run, &format!("{sql} {MAX_ROWS}"), all).await;
    let exact = exact.expect("an answer");
    assert_eq!((exact.rows.len(), exact.cut), (MAX_ROWS, None));
    let more = ask(&run, &format!("{sql} {}", MAX_ROWS + 1), all).await;
    let more = more.expect("an answer");
    assert_eq!((more.rows, more.cut), (exact.rows, Some(Cut::Rows)));

    let wide = format!("SELECT '{}' AS words FROM rows", "x".repeat(10_000));
    let wide = ask(&run, &wide, all).await.expect("an answer");
    assert_eq!(wide.cut, Some(Cut::Bytes));
    assert!(wide.rows.len() * 10_000 < MAX_BYTES && wide.rows.len() > 20);
}

/// Billions of comparisons, which would take minutes: one that makes rows all the time, and two
/// that never find any.
const ENDLESS: [&str; 3] = [
    "SELECT sum(a.elapsed * b.elapsed) FROM rows a CROSS JOIN rows b",
    "SELECT count(*) FROM rows a JOIN rows b ON a.elapsed + b.elapsed < 0",
    "SELECT count(*) FROM rows a JOIN rows b ON a.kind = b.kind AND a.elapsed + b.elapsed < 0",
];

#[tokio::test(flavor = "multi_thread")]
async fn a_query_ends_when_nobody_waits_for_it() {
    let run = run().await;
    for sql in ENDLESS {
        let question = Question {
            run: run.run.clone(),
            sql: sql.to_owned(),
            window: window(0, SAMPLES),
        };
        let (tell, told) = oneshot::channel();
        let resources = Resources::default();
        let work = tokio::task::spawn_blocking(move || answer(question, &resources, tell));
        let soon = tokio::time::timeout(Duration::from_secs(2), told).await;
        assert!(soon.is_err(), "{sql} has an answer: {soon:?}");
        let given_up = Instant::now();
        let ended = tokio::time::timeout(Duration::from_secs(20), work).await;
        ended.expect("it ends").expect("without a panic");
        println!("{sql} ended after {:?}", given_up.elapsed());
    }
}

#[tokio::test]
async fn a_query_that_needs_too_much_memory_ends() {
    let run = run().await;
    let resources = Resources {
        memory: 1024 * 1024,
        ..Resources::default()
    };
    // Both sets of values are held at once, and can't go anywhere else.
    let sql = "SELECT count(DISTINCT start), count(DISTINCT start + INTERVAL '1 second') FROM rows";
    let big = ask_with(&run, sql, window(0, SAMPLES), resources.clone()).await;
    assert_eq!(big, Err(QueryError::TooBig));
    // The next one is fine.
    let next = ask_with(&run, "SELECT 1 AS one", None, resources).await;
    assert_eq!(next.expect("an answer").rows, [[Cell::Whole(1)]]);
}
