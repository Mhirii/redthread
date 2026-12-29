//! The curves of the metrics beside a run. They are read as for its page.

use std::collections::BTreeMap;

use redthread_core::{FileId, ReadOutcome, RunId, TimeWindow, Timestamp};
use redthread_service::{
    AuthContext, File, MetricCurve, QueryError, RunAnalysis, Service, ServiceError,
};
use rmcp::model::JsonObject;
use serde_json::{Value, json};

use crate::setup::schema;
use crate::short::shorten;
use crate::tools::{self, Arguments, Expects, Failure, Named, Result};

/// How many curves come with their values at once.
const CURVES: usize = 10;
/// How many values each of them has.
const POINTS: usize = 300;
/// How many names a sentence lists.
const NAMES: usize = 40;

pub(crate) const TOOLS: &[Named] = &[Named {
    name: "get_metrics",
    what: tools::What::GetMetrics,
    description: "What was measured beside a run, such as CPU, memory or connections, from its \
                  files of metrics. Without curves: every curve with its unit and its lowest, \
                  average and highest value during the run. With curves, by their exact names: \
                  also their values, at most 10 curves and 300 values each. Of each stretch of \
                  time, only the highest value stays, so ask for a short time to see more. To find \
                  what was full when an incident began, look for a curve that was \
                  clearly lower before, rose to its highest value shortly before the incident, and \
                  stayed there. One that never changes says nothing. Times are in milliseconds since 1970, as in list_incidents.",
    arguments: Expects::Reading(arguments),
}];

fn arguments() -> JsonObject {
    let time = |which: &str| {
        json!({
            "type": "integer",
            "description": format!(
                "The {which} of the time to look at, in milliseconds since 1970. The whole run \
                 when from and to are left out."
            ),
        })
    };
    let id = |what: &str| json!({ "type": "string", "format": "uuid", "description": what });
    schema(
        json!({
            "run": id("The ID of a run, from list_projects."),
            "file": id("Only the curves of this file. All files of the run when left out."),
            "curves": {
                "type": "array", "items": { "type": "string" }, "maxItems": CURVES,
                "description": "The names of the curves whose values you need, as a call without \
                                them lists them.",
            },
            "from": time("start"),
            "to": time("end"),
            "full": {
                "type": "boolean",
                "description": "Every curve, also when there are very many.",
            },
        }),
        &["run"],
    )
}

fn window_of(arguments: &Arguments<'_>) -> Result<Option<TimeWindow>> {
    match (arguments.read("from")?, arguments.read("to")?) {
        (None, None) => Ok(None),
        (Some(from), Some(to)) => {
            let [from, to] = [from, to].map(Timestamp::from_millis);
            let window = TimeWindow::new(from, to);
            let window = window.map_err(|_| Failure::Refused("to is before from.".to_owned()));
            window.map(Some)
        }
        _ => Err(Failure::Refused("Give both from and to.".to_owned())),
    }
}

/// From the first value of these files to the last.
fn covered<'a>(files: impl Iterator<Item = &'a File>) -> Option<TimeWindow> {
    let times = files.filter_map(|file| match &file.outcome {
        Some(ReadOutcome::Metrics(read)) => Some((read.first?, read.last?)),
        _ => None,
    });
    let whole = times.reduce(|one, other| (one.0.min(other.0), one.1.max(other.1)));
    whole.and_then(|(first, last)| TimeWindow::new(first, last).ok())
}

/// `None` until its results are read.
async fn time_of_run(
    service: &Service,
    context: &AuthContext,
    run: RunId,
) -> Result<Option<TimeWindow>> {
    let RunAnalysis { result, .. } = service.analysis(context, run).await?;
    let phases = result.as_ref().and_then(|it| it["phases"].as_array());
    let window = |phase: Option<&Value>| -> Option<TimeWindow> {
        serde_json::from_value(phase?["phase"]["window"].clone()).ok()
    };
    let ends = phases.and_then(|all| window(all.first()).zip(window(all.last())));
    Ok(ends.and_then(|(first, last)| TimeWindow::new(first.start(), last.end()).ok()))
}

pub(crate) async fn get_metrics(
    service: &Service,
    context: &AuthContext,
    arguments: &Arguments<'_>,
) -> Result<Value> {
    let run: RunId = arguments.id("run")?;
    let full = arguments.full()?;
    let only: Option<FileId> = match arguments.read::<Option<Value>>("file")? {
        None => None,
        Some(_) => Some(arguments.id("file")?),
    };
    let asked: Option<Vec<String>> = arguments.read("curves")?;
    let asked = asked.unwrap_or_default();
    let window = window_of(arguments)?;
    let (_, files, _) = service.run(context, run).await?;
    let is_wanted = |file: &&File| only.is_none_or(|only| only == file.id);
    let with_curves = files.iter().filter(is_wanted).filter(|file| !file.left_out);
    let Some(all_of_it) = covered(with_curves) else {
        return Ok(json!({
            "run": run,
            "curves": [],
            "hint": "There are no metrics that were read here. Send a .csv with upload_file, or \
                     look in get_job_status.",
        }));
    };
    if asked.len() > CURVES {
        return Err(too_many(asked.len()));
    }
    let window = match window {
        Some(window) => window,
        None => {
            let of_run = time_of_run(service, context, run).await?;
            of_run.unwrap_or(all_of_it)
        }
    };
    let found = service.metrics(context, run, only, window, POINTS).await;
    let mut found = found.map_err(in_words)?;
    if let Some(unknown) = asked
        .iter()
        .find(|name| found.iter().all(|curve| curve.name != **name))
    {
        return Err(Failure::Refused(format!(
            "There is no curve {unknown}. {}",
            names(&found)
        )));
    }
    if !asked.is_empty() {
        found.retain(|curve| asked.contains(&curve.name));
        if found.len() > CURVES {
            return Err(too_many(found.len()));
        }
    }
    if found.iter().all(|curve| curve.spread.is_none()) {
        return Err(Failure::Refused(format!(
            "Nothing was measured from {} to {}. These metrics go from {} to {}. When they should \
             cover the run, their timezone may be wrong: see set_file_settings.",
            window.start().as_millis(),
            window.end().as_millis(),
            all_of_it.start().as_millis(),
            all_of_it.end().as_millis(),
        )));
    }
    let file_names: BTreeMap<FileId, &str> =
        files.iter().map(|it| (it.id, it.name.as_str())).collect();
    let curves = found.iter().map(|curve| {
        let mut one = about(curve, file_names.get(&curve.file).copied());
        if !asked.is_empty() {
            one["points"] = json!(curve.points);
        }
        one
    });
    let mut answer = json!({
        "run": run,
        "during": window,
        "curves": curves.collect::<Vec<_>>(),
    });
    if asked.is_empty() && !full {
        shorten(&mut answer, &["curves"]);
    }
    Ok(answer)
}

fn too_many(count: usize) -> Failure {
    Failure::Refused(format!(
        "These are {count} curves, and one call gives the values of at most {CURVES}. Ask for \
         fewer, or name one file."
    ))
}

fn names(found: &[MetricCurve]) -> String {
    let listed: Vec<_> = found
        .iter()
        .take(NAMES)
        .map(|it| it.name.as_str())
        .collect();
    let listed = listed.join(", ");
    match found.len().saturating_sub(NAMES) {
        0 => format!("There are: {listed}."),
        more => format!("There are: {listed}, and {more} more. Call without curves for all."),
    }
}

/// What the name says in brackets at its end. A number there only tells two of a name apart.
fn unit_of(name: &str) -> Option<&str> {
    let (_, unit) = name.strip_suffix(')')?.rsplit_once('(')?;
    let is_number = unit.chars().all(|letter| letter.is_ascii_digit());
    (!is_number).then_some(unit)
}

fn about(curve: &MetricCurve, file_name: Option<&str>) -> Value {
    let spread = curve.spread;
    json!({
        "file": curve.file,
        "file_name": file_name,
        "name": curve.name,
        "unit": unit_of(&curve.name),
        "first": spread.map(|it| it.first),
        "last": spread.map(|it| it.last),
        "lowest": spread.map(|it| it.lowest),
        "average": spread.map(|it| it.average),
        "highest": spread.map(|it| it.highest),
    })
}

fn in_words(error: ServiceError) -> Failure {
    let sentence = match &error {
        ServiceError::Query(QueryError::TooSlow) => {
            "Reading the metrics took too long, so it was stopped. Name one file."
        }
        ServiceError::QueriesBusy => "This server reads for others already. Try again in a moment.",
        _ => return Failure::Service(error),
    };
    Failure::Refused(sentence.to_owned())
}

#[cfg(test)]
mod tests {
    use super::unit_of;

    #[test]
    fn a_unit_stands_in_brackets_and_is_no_number() {
        assert_eq!(unit_of("heap (MiB)"), Some("MiB"));
        assert_eq!(unit_of("CPU(%)"), Some("%"));
        assert_eq!(unit_of("heap (2)"), None);
        assert_eq!(unit_of("db_pool_active"), None);
    }
}
