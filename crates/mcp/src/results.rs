//! Projects with their runs, and what the stored results say about a run. Nothing is worked out
//! again here: the numbers are those of the app.

use std::collections::BTreeMap;

use redthread_core::{
    AnalysisResult, ElementId, Incident, Outcome, Role, RunId, SampleOf, ScenarioRow, Sign,
};
use redthread_service::{AuthContext, Run, RunAnalysis, Service, ServiceError};
use serde_json::{Value, json};

use crate::tools::{Arguments, Result};

/// How many signs an incident has in the short version.
const SIGNS: usize = 3;
/// How many differences a comparison has in the short version.
const DIFFERENCES: usize = 20;

pub(crate) async fn list_projects(service: &Service, context: &AuthContext) -> Result<Value> {
    let mut projects = Vec::new();
    for project in service.projects(context).await? {
        let mut campaigns = Vec::new();
        for campaign in service.campaigns(context, project.id).await? {
            let mut one = json!({ "id": campaign.id, "name": campaign.name });
            // A client may not know that there are runs.
            if project.role.includes(Role::Edit) {
                let runs = service.runs(context, campaign.id).await?;
                one["runs"] = runs.iter().map(|(run, _)| about(run)).collect();
                one["limits_confirmed"] = json!(campaign.sla.is_some_and(|sla| sla.confirmed));
            }
            campaigns.push(one);
        }
        projects.push(json!({
            "id": project.id,
            "name": project.name,
            "role": project.role,
            "campaigns": campaigns,
        }));
    }
    Ok(json!({ "projects": projects }))
}

fn about(run: &Run) -> Value {
    json!({ "id": run.id, "number": run.number, "name": run.name, "kind": run.kind })
}

/// What the store has about a run, and the beginning of every answer about it.
struct Read {
    answer: Value,
    /// `None` until its files are read.
    result: Option<AnalysisResult>,
}

async fn read(service: &Service, context: &AuthContext, id: RunId) -> Result<Read> {
    let (run, ..) = service.run(context, id).await?;
    let RunAnalysis { state, result, .. } = service.analysis(context, id).await?;
    let result = result.map(serde_json::from_value).transpose();
    let result =
        result.map_err(|_| ServiceError::Internal("a stored result has an unknown shape"))?;
    let mut answer = json!({
        "run": about(&run),
        "campaign": run.campaign,
        "state": state.map(|state| state.as_str()),
    });
    if result.is_none() {
        answer["hint"] = json!("There are no results yet. Its files are missing or being read.");
    }
    Ok(Read { answer, result })
}

/// The names from the thread group down.
fn names(result: &AnalysisResult) -> BTreeMap<ElementId, String> {
    let elements = result.elements.iter();
    elements.map(|it| (it.id, it.names.join(" > "))).collect()
}

fn name(names: &BTreeMap<ElementId, String>, of: &SampleOf) -> String {
    match of {
        SampleOf::Element(id) => names.get(id).cloned().unwrap_or_else(|| id.to_string()),
        SampleOf::Label(label) => label.clone(),
    }
}

/// As it was stored, with a name for what it is about.
fn named<T: serde::Serialize>(
    names: &BTreeMap<ElementId, String>,
    of: &SampleOf,
    stored: &T,
) -> Value {
    let mut value = json!(stored);
    value["name"] = json!(name(names, of));
    value
}

pub(crate) async fn describe_run(
    service: &Service,
    context: &AuthContext,
    arguments: &Arguments<'_>,
) -> Result<Value> {
    let (id, full) = (arguments.id("run")?, arguments.full()?);
    let Read { mut answer, result } = read(service, context, id).await?;
    let Some(result) = result else {
        return Ok(answer);
    };
    let names = names(&result);
    let row = |row: &ScenarioRow| named(&names, &row.of, row);
    let phases = result.phases.iter().map(|it| &it.phase);
    answer["phases"] = json!(phases.collect::<Vec<_>>());
    answer["phases_from"] = json!(result.source);
    answer["phase_edges"] = json!(result.edges);
    answer["grouped_by"] = json!(result.grouped_by);
    let scenarios = result.scenarios.iter().map(|it| {
        let mut one = json!({
            "name": it.name,
            "actions": it.actions,
            "share": it.share,
            "all": it.all,
        });
        if full {
            one["rows"] = it.rows.iter().map(row).collect();
        }
        one
    });
    // The whole run comes first.
    answer["scenarios"] = scenarios.collect();
    let whole = result.scenarios.first();
    let broke = whole.into_iter().flat_map(|it| &it.rows);
    let broke = broke.filter(|row| !row.broke.is_empty());
    answer["over_a_limit"] = broke.map(row).collect();
    answer["judged"] = match &result.judged {
        None => json!(null),
        Some(judged) => {
            let verdicts = judged.verdicts.verdicts.iter();
            let count = |wanted: Outcome| {
                let found = verdicts.clone().filter(|it| it.run.outcome == wanted);
                found.count()
            };
            json!({
                "limits_kept": count(Outcome::Kept),
                "limits_broken": count(Outcome::Broken),
                "limits_with_too_few_samples": count(Outcome::TooFew),
                "incidents": judged.detected.incidents.len(),
                "baseline": judged.against.as_ref().map(|it| it.baseline),
            })
        }
    };
    if result.judged.is_none() {
        answer["hint"] = json!(NOT_JUDGED);
    }
    Ok(answer)
}

const NOT_JUDGED: &str = "Incidents and comparisons need confirmed limits for the campaign. Set \
                          them with set_sla.";

fn signs(names: &BTreeMap<ElementId, String>, signs: &[Sign], most: usize) -> Vec<Value> {
    let signs = signs.iter().take(most);
    signs.map(|sign| named(names, &sign.of, sign)).collect()
}

fn incidents(names: &BTreeMap<ElementId, String>, found: &[Incident], full: bool) -> Vec<Value> {
    let most = if full { usize::MAX } else { SIGNS };
    let one = |incident: &Incident| {
        let mut value = json!(incident);
        value["signs"] = json!(signs(names, &incident.signs, most));
        value["all_signs"] = json!(incident.signs.len());
        let led_to = incident.consequences.iter().map(|(element, failures)| {
            let of = SampleOf::Element(*element);
            json!({ "element": element, "name": name(names, &of), "failures": failures })
        });
        value["consequences"] = led_to.collect();
        if let Some(began) = &incident.began {
            let of = SampleOf::Element(began.request);
            value["began"]["name"] = json!(name(names, &of));
        }
        value
    };
    found.iter().map(one).collect()
}

pub(crate) async fn list_incidents(
    service: &Service,
    context: &AuthContext,
    arguments: &Arguments<'_>,
) -> Result<Value> {
    let (id, full) = (arguments.id("run")?, arguments.full()?);
    let Read { mut answer, result } = read(service, context, id).await?;
    let Some(result) = result else {
        return Ok(answer);
    };
    let names = names(&result);
    let Some(judged) = &result.judged else {
        answer["hint"] = json!(NOT_JUDGED);
        return Ok(answer);
    };
    let detected = &judged.detected;
    // Incidents name their phases by position in these.
    let phases = result.phases.iter().map(|it| &it.phase);
    answer["phases"] = json!(phases.collect::<Vec<_>>());
    answer["incidents"] = json!(incidents(&names, &detected.incidents, full));
    if full {
        let notes = detected.notes.iter().map(|note| {
            let mut value = json!(note);
            value["signs"] = json!(signs(&names, &note.signs, usize::MAX));
            value
        });
        answer["notes"] = notes.collect();
    }
    Ok(answer)
}

pub(crate) async fn compare_runs(
    service: &Service,
    context: &AuthContext,
    arguments: &Arguments<'_>,
) -> Result<Value> {
    let (id, full) = (arguments.id("run")?, arguments.full()?);
    let Read { mut answer, result } = read(service, context, id).await?;
    let Some(result) = result else {
        return Ok(answer);
    };
    let names = names(&result);
    let against = result.judged.as_ref().map(|judged| &judged.against);
    let Some(against) = against else {
        answer["hint"] = json!(NOT_JUDGED);
        return Ok(answer);
    };
    let Some(against) = against else {
        answer["hint"] = json!(
            "There is nothing to compare: this is the baseline, or the campaign has none with \
             results."
        );
        return Ok(answer);
    };
    let found = &against.comparison;
    let phases = result.phases.iter().map(|it| &it.phase);
    answer["phases"] = json!(phases.collect::<Vec<_>>());
    let most = if full { usize::MAX } else { DIFFERENCES };
    let differences = found.differences.iter().take(most);
    let differences = differences.map(|it| named(&names, &it.of, it));
    answer["against"] = json!({
        "baseline": against.baseline,
        "same_scripts": against.same_scripts,
        "same_load": against.same_load,
        "users": found.users,
        "baseline_users": found.baseline_users,
        "compared": found.compared,
        "elements": found.elements,
        "compared_phases": found.phases,
        "worse": incidents(&names, &found.incidents, full),
        "differences": differences.collect::<Vec<_>>(),
        "all_differences": found.differences.len(),
    });
    Ok(answer)
}
