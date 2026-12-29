//! Tools about the test script of a run: what it does with variables, and where the app can't
//! tell.

use std::collections::{BTreeMap, BTreeSet};

use redthread_core::{ElementId, RunId, ScriptResults};
use redthread_service::{AuthContext, ScriptAnswer, Service, ServiceError};
use rmcp::model::JsonObject;
use serde_json::{Value, json};

use crate::tools::{self, Argument, Arguments, Expects, Failure, Named, Result};

#[derive(Clone, Copy)]
pub(crate) enum What {
    GetScriptModel,
    ListScriptGaps,
    ResolveScriptGap,
}

pub(crate) const TOOLS: &[Named] = &[
    Named {
        name: "get_script_model",
        what: tools::What::Scripts(What::GetScriptModel),
        description: "What the test script of a run does, step by step: which variables each \
                      request reads and sets, and which request needs which other one. \
                      `without_source` lists variables that a step needs and nothing sets. With \
                      full, also the steps that use no variable.",
        arguments: Expects::Known(&[Argument::Run, Argument::Full]),
    },
    Named {
        name: "list_script_gaps",
        what: tools::What::Scripts(What::ListScriptGaps),
        description: "The scripts inside the test script of a run whose code doesn't show which \
                      variables they read or set, each with its steps, its code without \
                      credentials, and its content_hash. Until one is answered, failures that \
                      follow from another one can show as incidents of their own. \
                      `without_source` lists variables that nothing seems to set: one of these \
                      scripts probably does.",
        arguments: Expects::Known(&[Argument::Run]),
    },
    Named {
        name: "resolve_script_gap",
        what: tools::What::Scripts(What::ResolveScriptGap),
        description: "Says which variables a script reads and sets, after you read its code. \
                      Give only what the code really does. Two empty lists say that it does \
                      nothing with variables. The answer is kept for the project, for every run \
                      with the same script, and those are matched and analyzed again. Ask \
                      get_job_status until they are done.",
        arguments: Expects::Schema(answer),
    },
];

fn answer() -> JsonObject {
    let names = |what: &str| {
        json!({
            "type": "array",
            "items": { "type": "string", "minLength": 1, "maxLength": 200 },
            "maxItems": 100,
            "description": format!("The names of the variables that it {what}, without ${{}}."),
        })
    };
    let schema = json!({
        "type": "object",
        "properties": {
            "run": {
                "type": "string", "format": "uuid",
                "description": "The ID of a run with this script, from list_projects.",
            },
            "content_hash": {
                "type": "string",
                "description": "Which script, from list_script_gaps.",
            },
            "reads": names("reads"),
            "sets": names("sets each time it runs"),
        },
        "required": ["run", "content_hash", "reads", "sets"],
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
    let run: RunId = arguments.id("run")?;
    if matches!(what, What::ResolveScriptGap) {
        return resolve(service, context, run, arguments).await;
    }
    let full = arguments.full()?;
    let Some(script) = service.script_model(context, run).await? else {
        return Ok(json!({
            "hint": "There is no script to look at yet. It is missing or being read. Ask \
                     get_job_status.",
        }));
    };
    let names = paths(&script);
    Ok(match what {
        What::GetScriptModel => model(&script, &names, full),
        _ => gaps(&script, &names),
    })
}

/// The names from the thread group down.
fn paths(script: &ScriptResults) -> BTreeMap<ElementId, String> {
    let mut paths: BTreeMap<ElementId, String> = BTreeMap::new();
    for one in &script.elements {
        let name = &one.element.name;
        let around = one.element.parent.and_then(|id| paths.get(&id));
        let path = around.map_or_else(|| name.clone(), |around| format!("{around} > {name}"));
        paths.insert(one.element.id, path);
    }
    paths
}

fn step(names: &BTreeMap<ElementId, String>, id: ElementId) -> Value {
    json!({ "element": id, "name": names.get(&id) })
}

fn without_source(script: &ScriptResults, names: &BTreeMap<ElementId, String>) -> Value {
    let mut by_variable: BTreeMap<&str, Vec<Value>> = BTreeMap::new();
    for one in &script.without_source {
        let steps = by_variable.entry(&one.variable).or_default();
        steps.push(step(names, one.element));
    }
    let all = by_variable.into_iter();
    all.map(|(variable, steps)| json!({ "variable": variable, "needed_by": steps }))
        .collect()
}

fn model(script: &ScriptResults, names: &BTreeMap<ElementId, String>, full: bool) -> Value {
    let uses: BTreeMap<ElementId, _> = script.variables.iter().map(|it| (it.element, it)).collect();
    let steps = script.elements.iter().filter_map(|one| {
        let id = one.element.id;
        let own = uses.get(&id);
        if own.is_none() && !full {
            return None;
        }
        let mut value = step(names, id);
        value["kind"] = json!(one.element.kind);
        value["enabled"] = json!(one.element.enabled);
        value["samples"] = json!(one.matched + one.guessed);
        value["reads"] = json!(own.map_or(&[][..], |it| &it.reads));
        value["sets"] = json!(own.map_or(&[][..], |it| &it.sets));
        Some(value)
    });
    let needs = script.dependencies.iter().map(|it| {
        json!({
            "from": step(names, it.dependency.from),
            "to": step(names, it.dependency.to),
            "variable": it.dependency.variable,
            "results_say": it.check,
            "is_a_guess": it.guess,
        })
    });
    json!({
        "steps": steps.collect::<Vec<_>>(),
        "needs": needs.collect::<Vec<_>>(),
        "without_source": without_source(script, names),
        "gaps": script.gaps.iter().map(|it| &it.content_hash).collect::<BTreeSet<_>>().len(),
        "problems": script.problems,
    })
}

/// One for each script, however many steps have it.
fn gaps(script: &ScriptResults, names: &BTreeMap<ElementId, String>) -> Value {
    let mut found: Vec<Value> = Vec::new();
    let mut at: BTreeMap<&str, usize> = BTreeMap::new();
    for gap in &script.gaps {
        let place = *at.entry(&gap.content_hash).or_insert_with(|| {
            let mut one = json!({
                "content_hash": gap.content_hash,
                "code": gap.excerpt,
                "steps": [],
            });
            if gap.excerpt.is_empty() {
                one["hint"] = json!(
                    "The script is in a file of its own, which Redthread doesn't have. Its \
                     answer would change nothing."
                );
            }
            found.push(one);
            found.len() - 1
        });
        if let Some(steps) = found
            .get_mut(place)
            .and_then(|one| one["steps"].as_array_mut())
        {
            steps.push(step(names, gap.element));
        }
    }
    json!({ "gaps": found, "without_source": without_source(script, names) })
}

async fn resolve(
    service: &Service,
    context: &AuthContext,
    run: RunId,
    arguments: &Arguments<'_>,
) -> Result<Value> {
    let content_hash: String = arguments.read("content_hash")?;
    let answer = ScriptAnswer {
        reads: arguments.read("reads")?,
        sets: arguments.read("sets")?,
    };
    let done = service.resolve_script_gap(context, run, &content_hash, &answer);
    let runs = done.await.map_err(|error| match error {
        ServiceError::BadLabel => {
            Failure::Refused("Give at most 100 names, each with 1 to 200 characters.".to_owned())
        }
        ServiceError::NotFound => Failure::Refused(
            "Your user doesn't see this run, or it has no gap with this content_hash. Ask \
             list_script_gaps."
                .to_owned(),
        ),
        error => Failure::Service(error),
    })?;
    Ok(json!({
        "runs_matched_again": runs,
        "hint": "Wait until get_job_status says that they are done. Then list_incidents shows \
                 what is left.",
    }))
}
