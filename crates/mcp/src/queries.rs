//! Tools that ask the results of a run with SQL.

use redthread_core::{Piece, ProjectId, RunId, TimeWindow, Timestamp};
use redthread_service::{
    AuthContext, Cell, Cut, MAX_ANSWER_BYTES, MAX_ANSWER_ROWS, QUERY_TIME, QueryError, Service,
    ServiceError,
};
use rmcp::model::JsonObject;
use serde_json::{Value, json};

use crate::tools::{self, Arguments, Expects, Failure, Named, Result};

#[derive(Clone, Copy)]
pub(crate) enum What {
    QueryRun,
    Search,
}

pub(crate) const TOOLS: &[Named] = &[
    Named {
        name: "query_run",
        what: tools::What::Queries(What::QueryRun),
        description: "Asks the results of one run with a SELECT of DataFusion's SQL. Look at \
                  describe_run and list_incidents first. It knows three tables. \
                  counts: how many samples took how long, for each 10 s: bucket (a time), kind, \
                  element, label (only without an element), elapsed, samples, failures. It is \
                  small, so use it for the whole run. \
                  rows: one row for each sample: file, row, line, kind (request, transaction or \
                  unknown), start (a time), elapsed, pauses, element, found (matched, guessed or \
                  unmatched), label, code, success, thread, injector, all_threads, group_threads, \
                  bytes, latency, connect, recorded_as and recorded (the name and the value \
                  of a column that the tester added, such as a pod). It needs from and to, and holds only what started \
                  between them. \
                  needs: what each request needed from the ones before it: file, row, start, \
                  success, thread, iteration, element, and the lists failed_rows and \
                  dependencies (read them with unnest, no other function for lists is there). \
                  Lengths of time are whole milliseconds. Never count transactions together with \
                  requests. element is the ID that describe_run names. An answer has at most 500 \
                  rows and 256 KiB, and `cut` says when there was more. A query ends after 30 s, \
                  and two run at once.",
        arguments: Expects::Reading(arguments),
    },
    Named {
        name: "search",
        what: tools::What::Queries(What::Search),
        description: "Finds cards and files in all campaigns of a project by the words in them, such as \
                  an error message, a request or a metric. Every word has to be there. At most 30 \
                  cards and 30 files, the best first, and `more` says when there are others.",
        arguments: Expects::Reading(search_arguments),
    },
];

fn search_arguments() -> JsonObject {
    crate::setup::schema(
        json!({
            "project": {
                "type": "string", "format": "uuid",
                "description": "The ID of a project, from list_projects.",
            },
            "words": { "type": "string", "description": "One or more words, or parts of them." },
        }),
        &["project", "words"],
    )
}

fn arguments() -> JsonObject {
    let time = |which: &str| {
        json!({
            "type": "integer",
            "description": format!(
                "The {which} of the time window for rows, in milliseconds since 1970, as \
                 describe_run gives times. Only rows is limited by it, not counts or needs."
            ),
        })
    };
    let schema = json!({
        "type": "object",
        "properties": {
            "run": {
                "type": "string", "format": "uuid",
                "description": "The ID of a run, from list_projects.",
            },
            "sql": {
                "type": "string",
                "description": "One SELECT, such as SELECT bucket, sum(samples) AS samples FROM \
                                counts WHERE kind = 'request' GROUP BY bucket ORDER BY bucket",
            },
            "from": time("start"),
            "to": time("end"),
        },
        "required": ["run", "sql"],
        "additionalProperties": false,
    });
    match schema {
        Value::Object(schema) => schema,
        _ => JsonObject::new(),
    }
}

pub(crate) async fn run(
    service: &Service,
    context: &AuthContext,
    what: What,
    arguments: &Arguments<'_>,
) -> Result<Value> {
    match what {
        What::QueryRun => query_run(service, context, arguments).await,
        What::Search => search(service, context, arguments).await,
    }
}

async fn search(
    service: &Service,
    context: &AuthContext,
    arguments: &Arguments<'_>,
) -> Result<Value> {
    let project: ProjectId = arguments.id("project")?;
    let words: String = arguments.read("words")?;
    let found = service.search(context, project, &words).await?;
    let text = |line: &[Piece]| line.iter().map(|it| it.text.as_str()).collect::<String>();
    let cards = found.cards.iter().map(|card| {
        json!({
            "id": card.id,
            "title": card.title,
            "type": card.kind,
            "campaign": card.campaign,
            "campaign_name": card.campaign_name,
            "line": text(&card.line),
        })
    });
    let files = found.files.iter().map(|file| {
        json!({
            "id": file.id,
            "name": file.name,
            "kind": file.kind.as_str(),
            "run": file.run,
            "run_number": file.run_number,
            "run_name": file.run_name,
            "campaign_name": file.campaign_name,
            "line": text(&file.line),
        })
    });
    Ok(json!({
        "cards": cards.collect::<Vec<_>>(),
        "files": files.collect::<Vec<_>>(),
        "more": found.more,
    }))
}

async fn query_run(
    service: &Service,
    context: &AuthContext,
    arguments: &Arguments<'_>,
) -> Result<Value> {
    let run: RunId = arguments.id("run")?;
    let sql: Option<String> = arguments.read("sql")?;
    let window = match (arguments.read("from")?, arguments.read("to")?) {
        (None, None) => None,
        (Some(from), Some(to)) => {
            let [from, to] = [from, to].map(Timestamp::from_millis);
            let window = TimeWindow::new(from, to);
            Some(window.map_err(|_| Failure::Refused("to is before from.".to_owned()))?)
        }
        _ => return Err(Failure::Refused("Give both from and to.".to_owned())),
    };
    // Without any SQL it is refused there, once it is known that this user sees the run.
    let answer = service.query_run(context, run, sql.unwrap_or_default(), window);
    let Some(answer) = answer.await.map_err(in_words)? else {
        return Ok(json!({
            "hint": "There are no results yet. Its files are missing or being read. Ask \
                     get_job_status.",
        }));
    };
    let rows = answer.rows.into_iter();
    let rows = rows.map(|row| row.into_iter().map(value).collect::<Vec<_>>());
    Ok(json!({
        "columns": answer.columns,
        "rows": rows.collect::<Vec<_>>(),
        "cut": answer.cut.map(|cut| match cut {
            Cut::Rows => format!(
                "There are more than {MAX_ANSWER_ROWS} rows, and these are the first. Group them, \
                 or ask for fewer."
            ),
            Cut::Bytes => format!(
                "There is more than {} KiB, and this is the start. Ask for fewer columns or rows.",
                MAX_ANSWER_BYTES / 1024
            ),
        }),
    }))
}

fn value(cell: Cell) -> Value {
    match cell {
        Cell::Nothing => Value::Null,
        Cell::Yes(yes) => json!(yes),
        Cell::Whole(whole) => json!(whole),
        Cell::Number(number) => json!(number),
        Cell::At(at) => json!(at),
        Cell::Text(text) => json!(text),
    }
}

/// What a query did wrong, for whoever wrote it.
fn in_words(error: ServiceError) -> Failure {
    let sentence = match &error {
        ServiceError::Query(QueryError::Refused(why)) => why.for_the_caller().to_owned(),
        ServiceError::Query(QueryError::TooSlow) => format!(
            "The query took longer than {} s, so it was stopped. Ask for less at once: a shorter \
             time window, or counts and not rows.",
            QUERY_TIME.as_secs()
        ),
        ServiceError::Query(QueryError::TooBig) => "The query needs more memory than it may use, \
             so it was stopped. Ask for a shorter time window, or group by fewer things."
            .to_owned(),
        ServiceError::QueriesBusy => {
            "Two queries run already on this server. Try again in a moment.".to_owned()
        }
        _ => return Failure::Service(error),
    };
    Failure::Refused(sentence)
}
