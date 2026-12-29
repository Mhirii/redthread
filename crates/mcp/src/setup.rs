//! Tools that take a test from its files to its results.

use redthread_core::{
    CampaignId, DateOrder, FileId, FileKind, FileState, Limits, PART_SIZE, ProjectId, ReadOutcome,
    ReadingState, Refusal, Role, RowTime, RunId, RunKind, ScriptRefusal, Slas, Timestamp,
    part_count,
};
use redthread_service::{AuthContext, Campaign, File, RunScript, Service, ServiceError};
use rmcp::model::JsonObject;
use serde_json::{Value, json};

use crate::tools::{self, Argument, Arguments, Expects, Failure, Named, Result};

#[derive(Clone, Copy)]
pub(crate) enum What {
    GetJobStatus,
    CreateProject,
    CreateCampaign,
    CreateRun,
    UpdateRun,
    SetPhases,
    SetSla,
    UploadFile,
    SetFileSettings,
}

const fn named(
    name: &'static str,
    what: What,
    description: &'static str,
    arguments: Expects,
) -> Named {
    Named {
        name,
        what: tools::What::Setup(what),
        description,
        arguments,
    }
}

pub(crate) const TOOLS: &[Named] = &[
    named(
        "get_job_status",
        What::GetJobStatus,
        "How far the files of a run are: being uploaded, read, matched with the script, or \
         analyzed. `missing` says what stops it and which tool helps. While `working` is true, ask \
         again after some seconds. `files` and `pictures` list what is there, with its size, so that \
         you don't send a file twice. Once `done` is true, go on with describe_run and \
         list_incidents. When only limits are missing, it is an error.",
        Expects::Known(&[Argument::Run]),
    ),
    named(
        "create_project",
        What::CreateProject,
        "Creates a project, which holds campaigns. Look in list_projects first, because it may be \
         there already. Only a person can rename or delete it.",
        Expects::Schema(|| {
            let workspace = json!({
                "type": "string", "format": "uuid",
                "description": "Only needed when your user can create projects in several \
                                workspaces. Without it, the error lists them.",
            });
            schema(json!({ "name": name(), "workspace": workspace }), &["name"])
        }),
    ),
    named(
        "create_campaign",
        What::CreateCampaign,
        "Creates a campaign in a project: the runs of one test, with one board and one set of \
         limits. It starts with a copy of the limits of the project's last campaign, if there is \
         one. They don't count before set_sla or a person confirms them.",
        Expects::Schema(|| {
            let project = id("The ID of a project, from list_projects or create_project.");
            let properties = json!({ "project": project, "name": name() });
            schema(properties, &["project", "name"])
        }),
    ),
    named(
        "create_run",
        What::CreateRun,
        "Creates a run in a campaign: one execution of the test. Then send its JTL and its JMX \
         with upload_file.",
        Expects::Schema(|| {
            let kinds = RunKind::ALL.map(RunKind::as_str);
            let kind = json!({
                "type": "string", "enum": kinds,
                "description": "What it was meant to measure. The others are compared with the \
                                baseline.",
            });
            let campaign = id("The ID of a campaign, from list_projects or create_campaign.");
            let properties = json!({ "campaign": campaign, "name": name(), "kind": kind });
            schema(properties, &["campaign"])
        }),
    ),
    named(
        "update_run",
        What::UpdateRun,
        "Gives a run the name or the type that it doesn't have yet, such as baseline once you know \
         which run is the reference. Then the others are compared with it. What is there stays, \
         because a person may have set it, and so does the baseline of a campaign that has one: \
         then nothing changes, and the answer says what is there.",
        Expects::Schema(|| {
            let kinds = RunKind::ALL.map(RunKind::as_str);
            let properties = json!({
                "run": id("The ID of a run, from list_projects or create_run."),
                "name": name(),
                "kind": {
                    "type": "string", "enum": kinds,
                    "description": "What it was meant to measure.",
                },
            });
            schema(properties, &["run"])
        }),
    ),
    named(
        "set_phases",
        What::SetPhases,
        "Moves the edges between the phases of a run, when describe_run shows that they were \
         guessed wrong, such as a ramp-up that ends too early. Give all edges, also those that \
         stay. The run is analyzed again after it. When someone moved them before, nothing \
         changes, and the answer says so.",
        Expects::Schema(|| {
            let properties = json!({
                "run": id("The ID of a run, from list_projects or create_run."),
                "edges": {
                    "type": "array", "items": { "type": "integer" }, "minItems": 1,
                    "description": "Where one phase ends and the next begins, in milliseconds \
                                    since 1970, in the order of time. One less than there are \
                                    phases. Each phase keeps at least 10 s.",
                },
            });
            schema(properties, &["run", "edges"])
        }),
    ),
    named(
        "set_sla",
        What::SetSla,
        "Sets the limits of a campaign. They count as confirmed at once, and all its runs are \
         analyzed again. They replace all limits that were there, also those that a person set, so \
         send the whole set. The answer gives the old ones under `replaced`: tell your user when \
         it isn't null. Never invent limits: take them from your user or from a document of the \
         test.",
        Expects::Schema(|| {
            let limits = |of: &str| {
                json!({
                    "type": "object",
                    "description": format!(
                        "{of} avg_ms and percentiles such as p90_ms or p95_ms are whole \
                         milliseconds. error_rate is a share from 0 to 1, such as 0.01 for 1%."
                    ),
                    "additionalProperties": { "type": "number" },
                })
            };
            let overrides = json!({
                "type": "object",
                "description": "Other limits for single user actions or requests, by their name.",
                "additionalProperties": limits("Those of this one."),
            });
            let properties = json!({
                "campaign": id("The ID of a campaign, from list_projects or create_campaign."),
                "default": limits("For every user action, and every request in none."),
                "overrides": overrides,
            });
            schema(properties, &["campaign"])
        }),
    ),
    named(
        "upload_file",
        What::UploadFile,
        "Announces a file of a run, also packed as .gz or .zip: its JTL, its JMX, its jmeter.log, \
         a .csv with metrics such as CPU or connections over time, or, not packed, a screenshot \
         as .png, .jpg or .webp with at most 10 MB. Only your user sees a screenshot until a card \
         shows it: put it on one with propose_ops. Gives a shell script that \
         sends it. Save the script to a file and run it with sh, where the file is and \
         the variable REDTHREAD_TOKEN holds your token. It needs curl. If it stops, run the same \
         script again: it sends only the parts that are missing. Don't call this tool again for \
         that, because it would announce a second file.",
        Expects::Schema(|| {
            let properties = json!({
                "run": id("The ID of a run, from list_projects or create_run."),
                "path": {
                    "type": "string",
                    "description": "The full path of the file on your side. Only its last part, \
                                    the name, is kept.",
                },
                "size": {
                    "type": "integer", "minimum": 1,
                    "description": "The exact size in bytes, as wc -c gives it.",
                },
                "injector": {
                    "type": "string",
                    "description": "The load generator it comes from, when there are several.",
                },
            });
            schema(properties, &["run", "path", "size"])
        }),
    ),
    named(
        "set_file_settings",
        What::SetFileSettings,
        "Says how to read an uploaded file, and whether it counts. What you leave out stays as it \
         is. What you send replaces what is there, also when a person chose it, so read \
         get_job_status first. The file is read again when needed. With nothing but the file, one \
         that failed on the server is tried again.",
        Expects::Schema(|| {
            let properties = json!({
                "file": id("The ID of a file, from upload_file or get_job_status."),
                "timezone": {
                    "type": "string",
                    "description": "For times written without one, such as Europe/Zurich or UTC.",
                },
                "date_order": {
                    "type": "string", "enum": ["year_first", "day_first", "month_first"],
                    "description": "For dates like 03/04/2026. Don't guess it: look at the \
                                    file or ask your user.",
                },
                "row_time": {
                    "type": "string", "enum": ["start", "end"],
                    "description": "Whether the time of a request is when it started or ended.",
                },
                "accept_broken": {
                    "type": "boolean",
                    "description": "Continue although more than 1% of the lines are broken.",
                },
                "left_out": {
                    "type": "boolean",
                    "description": "The file stays stored and counts for nothing.",
                },
                "main_script": {
                    "type": "boolean",
                    "description": "This JMX is the main one. No other is any more.",
                },
            });
            schema(properties, &["file"])
        }),
    ),
];

pub(crate) fn schema(properties: Value, needed: &[&str]) -> JsonObject {
    [
        ("type", json!("object")),
        ("properties", properties),
        ("required", json!(needed)),
        ("additionalProperties", json!(false)),
    ]
    .into_iter()
    .map(|(key, value)| (key.to_owned(), value))
    .collect()
}

fn id(from: &str) -> Value {
    json!({ "type": "string", "format": "uuid", "description": from })
}

fn name() -> Value {
    json!({ "type": "string", "description": "At most 200 characters on one line." })
}

/// `address` is where people and agents reach the server, such as `https://redthread.example.com`.
pub(crate) async fn run(
    service: &Service,
    context: &AuthContext,
    what: What,
    arguments: &Arguments<'_>,
    address: &str,
) -> Result<Value> {
    match what {
        What::GetJobStatus => get_job_status(service, context, arguments).await,
        What::CreateProject => create_project(service, context, arguments).await,
        What::CreateCampaign => create_campaign(service, context, arguments).await,
        What::CreateRun => create_run(service, context, arguments).await,
        What::UpdateRun => update_run(service, context, arguments).await,
        What::SetPhases => set_phases(service, context, arguments).await,
        What::SetSla => set_sla(service, context, arguments).await,
        What::UploadFile => upload_file(service, context, arguments, address).await,
        What::SetFileSettings => set_file_settings(service, context, arguments).await,
    }
}

/// Says what to do about an error that the caller can fix.
fn explained(error: ServiceError) -> Failure {
    let sentence = match &error {
        ServiceError::BadName(_) => {
            "A name needs 1 to 200 characters on one line. That also goes for file names."
        }
        ServiceError::NameTaken => {
            "There is a project with this name already. Look in list_projects and use it, or \
             choose another name."
        }
        ServiceError::UnsupportedFile => {
            "Only JTL and JMX files, a log of JMeter, metrics as CSV, and pictures can be \
             uploaded. The name must end in .jtl, .jmx, .log or .csv, and .gz or .zip may follow, \
             or in .png, .jpg, .jpeg or .webp."
        }
        ServiceError::EmptyFile => "The file is empty.",
        ServiceError::BadEdges(_) => {
            "The phases can't be split there. Give one edge less than there are phases, in the \
             order of time and inside the run, with at least 10 s between them."
        }
        ServiceError::PhasesChanged => {
            "The run is still being read or analyzed. Ask get_job_status, and try again once it \
             is done."
        }
        ServiceError::FileTooBig => {
            "The file is bigger than this server takes. A picture has at most 10 MB. Pack it as .gz, or ask whoever runs the \
             server to raise the limit."
        }
        ServiceError::UnknownTimezone => {
            "There is no timezone with this name. Use one such as Europe/Zurich or UTC."
        }
        ServiceError::NotAScript => "Only a JMX can be the main script.",
        ServiceError::BadLimits => {
            "These can't be the limits: there is none in it, or a name is empty."
        }
        _ => return error.into(),
    };
    Failure::Refused(sentence.to_owned())
}

async fn create_project(
    service: &Service,
    context: &AuthContext,
    arguments: &Arguments<'_>,
) -> Result<Value> {
    let named: Option<String> = arguments.read("workspace")?;
    let workspace = if named.is_some() {
        arguments.id("workspace")?
    } else {
        let mut possible = service.workspaces(context).await?;
        possible.retain(|one| one.role.includes(Role::Edit));
        match possible.as_slice() {
            [] => return Err(ServiceError::Forbidden.into()),
            [only] => only.id,
            several => {
                let several = several
                    .iter()
                    .map(|one| format!("{} ({})", one.id, one.name));
                let several: Vec<_> = several.collect();
                return Err(Failure::Refused(format!(
                    "Say in which workspace: {}. Ask your user if you don't know.",
                    several.join(", ")
                )));
            }
        }
    };
    let name: String = arguments.read("name")?;
    let created = service.create_project(context, workspace, &name).await;
    let created = created.map_err(explained)?;
    Ok(json!({ "project": created.id, "name": created.name }))
}

async fn create_campaign(
    service: &Service,
    context: &AuthContext,
    arguments: &Arguments<'_>,
) -> Result<Value> {
    let project: ProjectId = arguments.id("project")?;
    let name: String = arguments.read("name")?;
    let created = service.create_campaign(context, project, &name).await;
    let created = created.map_err(explained)?;
    let hint = if created.sla.is_some() {
        "These limits come from an earlier campaign and don't count yet. Ask your user whether \
         they fit, then send them with set_sla."
    } else {
        "It has no limits yet. Without them, no incidents are found. Set them with set_sla."
    };
    Ok(json!({
        "campaign": created.id,
        "name": created.name,
        "limits": limits_of(&created),
        "hint": hint,
    }))
}

async fn create_run(
    service: &Service,
    context: &AuthContext,
    arguments: &Arguments<'_>,
) -> Result<Value> {
    let campaign: CampaignId = arguments.id("campaign")?;
    let name: Option<String> = arguments.read("name")?;
    let kind: Option<RunKind> = arguments.read("kind")?;
    let created = service.create_run(context, campaign, name.as_deref(), kind);
    let created = created.await.map_err(explained)?;
    Ok(json!({
        "run": created.id,
        "number": created.number,
        "name": created.name,
        "kind": created.kind,
    }))
}

async fn update_run(
    service: &Service,
    context: &AuthContext,
    arguments: &Arguments<'_>,
) -> Result<Value> {
    let run: RunId = arguments.id("run")?;
    let name: Option<String> = arguments.read("name")?;
    let kind: Option<RunKind> = arguments.read("kind")?;
    let filled = service.fill_run(context, run, name.as_deref(), kind).await;
    let (now, is_filled) = filled.map_err(explained)?;
    let mut answer = json!({
        "changed": is_filled,
        "run": now.id,
        "number": now.number,
        "name": now.name,
        "kind": now.kind,
    });
    if !is_filled {
        answer["hint"] = json!(
            "Nothing changed: it has another name or type already, or another run is the baseline. \
             A person may have set that, so only your user changes it, in the app."
        );
    }
    Ok(answer)
}

async fn set_phases(
    service: &Service,
    context: &AuthContext,
    arguments: &Arguments<'_>,
) -> Result<Value> {
    let run: RunId = arguments.id("run")?;
    let edges: Vec<i64> = arguments.read("edges")?;
    let edges = edges.into_iter().map(Timestamp::from_millis).collect();
    let moved = service.move_phases_once(context, run, edges).await;
    let is_moved = moved.map_err(explained)?;
    let hint = if is_moved {
        "The run is analyzed again now. Ask get_job_status until it is done."
    } else {
        "Nothing changed: these edges were moved before, maybe by a person. Your user can move \
         them on the page of the run, or go back to the guess there."
    };
    Ok(json!({ "changed": is_moved, "run": run, "hint": hint }))
}

/// In the words that `set_sla` takes.
fn limits_of(campaign: &Campaign) -> Value {
    let Some(sla) = &campaign.sla else {
        return Value::Null;
    };
    let Slas { default, overrides } = &sla.rules;
    let overrides = overrides
        .iter()
        .map(|(name, limits)| (name.clone(), written(limits)));
    json!({
        "default": written(default),
        "overrides": overrides.collect::<JsonObject>(),
        "confirmed": sla.confirmed,
        "copied_from": sla.from,
    })
}

fn written(limits: &Limits) -> Value {
    let mut all = JsonObject::new();
    if let Some(average) = limits.average {
        all.insert("avg_ms".to_owned(), json!(average.0));
    }
    for (percentile, time) in &limits.percentiles {
        all.insert(format!("p{}_ms", percentile.percent()), json!(time.0));
    }
    if let Some(share) = limits.error_rate {
        let share = f64::from(share.millionths()) / 1_000_000.0;
        all.insert("error_rate".to_owned(), json!(share));
    }
    Value::Object(all)
}

async fn set_sla(
    service: &Service,
    context: &AuthContext,
    arguments: &Arguments<'_>,
) -> Result<Value> {
    let campaign: CampaignId = arguments.id("campaign")?;
    let mut file = JsonObject::new();
    for part in ["default", "overrides"] {
        if let Some(limits) = arguments.read::<Option<JsonObject>>(part)? {
            file.insert(part.to_owned(), Value::Object(limits));
        }
    }
    let before = service.campaign(context, campaign).await?;
    // JSON is YAML too, so both ways in read limits alike.
    let text = Value::Object(file).to_string();
    let rules = service.read_sla(context, campaign, &text).await?;
    let rules =
        rules.map_err(|error| Failure::Refused(format!("The limits can't be read: {error}.")))?;
    let saved = service.set_sla(context, campaign, &rules).await;
    let saved = saved.map_err(explained)?;
    Ok(json!({
        "campaign": saved.id,
        "limits": limits_of(&saved),
        "replaced": limits_of(&before),
    }))
}

async fn upload_file(
    service: &Service,
    context: &AuthContext,
    arguments: &Arguments<'_>,
    address: &str,
) -> Result<Value> {
    let run: RunId = arguments.id("run")?;
    let path: String = arguments.read("path")?;
    let size: u64 = arguments.read("size")?;
    let injector: Option<String> = arguments.read("injector")?;
    if path.chars().any(char::is_control) {
        return Err(Failure::Refused(
            "The path holds a line break or another control character. Rename the file first."
                .to_owned(),
        ));
    }
    let name = path.rsplit('/').next().unwrap_or(&path);
    let hint = if FileKind::of(name) == Some(FileKind::Picture) {
        "Save the script to a file and run it with sh. If it stops, run it again. Then put the \
         picture on a card as evidence, with propose_ops and {type: file, file}."
    } else {
        "Save the script to a file and run it with sh. If it stops, run it again. Then ask \
         get_job_status."
    };
    let settings = Default::default();
    let started = service.start_upload(context, run, name, size, injector.as_deref(), &settings);
    let started = started.await.map_err(explained)?;
    Ok(json!({
        "file": started.id,
        "name": started.name,
        "parts": part_count(size),
        "script": script(address, started.id, &path, size),
        "hint": hint,
    }))
}

/// As one word of a shell, whatever is in it.
pub(crate) fn quoted(text: &str) -> String {
    format!("'{}'", text.replace('\'', r"'\''"))
}

/// Sends a file in parts. It begins by asking to finish, because the answer names the parts that
/// are missing, so a second start goes on where the first one stopped. The token goes to curl
/// through a file descriptor, where no list of processes shows it.
fn script(address: &str, file: FileId, path: &str, size: u64) -> String {
    let (path, url) = (quoted(path), quoted(&format!("{address}/api/files/{file}")));
    format!(
        r#"#!/bin/sh
# Sends one file to Redthread. Run it again if it stops: it sends only what is missing.
set +x
file={path}
url={url}
size={size}
: "${{REDTHREAD_TOKEN:?must hold your token}}"

if [ ! -f "$file" ] || [ "$(wc -c < "$file")" -ne "$size" ]; then
  echo "The file isn't there, or it doesn't have $size bytes any more." >&2
  exit 1
fi

# Prints the answer, a space and the status.
call() {{
  curl -sS --connect-timeout 20 --max-time 600 -K /dev/fd/3 -w ' %{{http_code}}' "$@" 3<<END
header = "Authorization: Bearer $REDTHREAD_TOKEN"
END
}}

# Ends the script, unless trying again can help.
check() {{
  case "${{1##* }}" in
    2??|000|408|409|429|5??) ;;
    *) echo "The server refused it: $1" >&2; exit 1 ;;
  esac
}}

tries=0
while :; do
  answer=$(call -d '' "$url/complete")
  check "$answer"
  if [ "${{answer##* }}" = 200 ]; then
    echo "The whole file arrived."
    exit 0
  fi
  tries=$((tries + 1))
  if [ "$tries" -gt 7 ]; then
    echo "It doesn't go on: $answer. Run this again later." >&2
    exit 1
  fi
  [ "$tries" -eq 1 ] || sleep $((tries * 5))
  for number in $(printf '%s\n' "$answer" | sed -n 's/.*"missing":\[\([0-9,]*\)\].*/\1/p' | tr , ' '); do
    sent=$(dd if="$file" bs={PART_SIZE} skip=$((number - 1)) count=1 2>/dev/null |
      call -X PUT -H 'Content-Type: application/octet-stream' --data-binary @- "$url/parts/$number")
    check "$sent"
    [ "${{sent##* }}" = 204 ] || break
    tries=0
  done
done
"#
    )
}

async fn set_file_settings(
    service: &Service,
    context: &AuthContext,
    arguments: &Arguments<'_>,
) -> Result<Value> {
    let id: FileId = arguments.id("file")?;
    let timezone: Option<String> = arguments.read("timezone")?;
    let date_order: Option<DateOrder> = arguments.read("date_order")?;
    let row_time: Option<RowTime> = arguments.read("row_time")?;
    let accept_broken: Option<bool> = arguments.read("accept_broken")?;
    let left_out: Option<bool> = arguments.read("left_out")?;
    let main_script: Option<bool> = arguments.read("main_script")?;

    let found = service.file(context, id).await?;
    let mut settings = found.settings;
    settings.timezone = timezone.or(settings.timezone);
    settings.date_order = date_order.or(settings.date_order);
    settings.row_time = row_time.unwrap_or(settings.row_time);
    settings.accept_broken = accept_broken.unwrap_or(settings.accept_broken);
    let changed = service.set_read_settings(
        context,
        id,
        &settings,
        left_out.unwrap_or(found.left_out),
        main_script.unwrap_or(found.main_script),
    );
    let changed = changed.await.map_err(explained)?;
    Ok(about(&changed))
}

fn is_working(state: ReadingState) -> bool {
    matches!(state, ReadingState::Waiting | ReadingState::Reading)
}

fn about(file: &File) -> Value {
    let mut about = json!({
        "file": file.id,
        "name": file.name,
        "kind": file.kind.as_str(),
        "size": file.size,
        "state": file.reading.map_or(FileState::Uploading.as_str(), ReadingState::as_str),
        "settings": file.settings,
        "left_out": file.left_out,
        "main_script": file.main_script,
    });
    match file.reading {
        None => {
            about["parts"] = json!(part_count(file.size));
            about["parts_missing"] = json!(file.missing.len());
        }
        Some(ReadingState::Reading) => {
            about["percent_read"] = json!(file.bytes_read * 100 / file.size.max(1));
        }
        Some(_) => about["outcome"] = json!(file.outcome),
    }
    about
}

/// What someone has to do about a file, if anything.
fn missing_for(file: &File) -> Option<String> {
    let what = match file.reading {
        None => format!(
            "{} of its parts are missing. Run its upload script, again if it stopped. If the \
             script is lost, leave this file out and call upload_file.",
            file.missing.len()
        ),
        Some(ReadingState::Failed) => "Reading it failed on the server. Try again with \
                                       set_file_settings and nothing but the file."
            .to_owned(),
        Some(ReadingState::Refused) => match &file.outcome {
            Some(ReadOutcome::Refused(refusal)) => about_refusal(refusal),
            _ => "It can't be used. Leave it out with set_file_settings.".to_owned(),
        },
        Some(ReadingState::Waiting | ReadingState::Reading | ReadingState::Read) => return None,
    };
    Some(format!("File {}: {what}", file.id))
}

fn about_refusal(refusal: &Refusal) -> String {
    match refusal {
        Refusal::AmbiguousDate { line } => format!(
            "the date in line {line} can be read in two ways. Set date_order with \
             set_file_settings."
        ),
        Refusal::TooManyBroken {
            broken,
            total,
            first,
        } => format!(
            "{broken} of {total} lines are broken, the first is line {first}. Send a whole file, \
             or set accept_broken with set_file_settings if your user agrees."
        ),
        Refusal::Duplicate { of } => format!(
            "it is the same as file {of} of this run. Set left_out for one of them with \
             set_file_settings."
        ),
        Refusal::MissingColumn {
            column, setting, ..
        } => format!(
            "the column {column} is missing. JMeter saves it with {setting}. Set left_out with \
             set_file_settings, and send a file that has it."
        ),
        other => format!(
            "it can't be used, with the reason {}. Set left_out with set_file_settings, and send \
             another file.",
            other.code()
        ),
    }
}

fn missing_for_script(script: &RunScript) -> Option<String> {
    let text = match (script.state, &script.refusal) {
        (ReadingState::Failed, _) => "Matching the script with the results failed on the server. \
                                      Try again with set_file_settings and nothing but the JMX."
            .to_owned(),
        (ReadingState::Refused, Some(ScriptRefusal::ChooseMain { scripts })) => {
            let scripts: Vec<_> = scripts.iter().map(ToString::to_string).collect();
            format!(
                "Several files could be the main script: {}. Set main_script for one of them with \
                 set_file_settings.",
                scripts.join(", ")
            )
        }
        (ReadingState::Refused, _) => "The script can't be used. `script` says why. Send another \
                                       JMX, and set left_out for this one with set_file_settings."
            .to_owned(),
        (ReadingState::Waiting | ReadingState::Reading | ReadingState::Read, _) => return None,
    };
    Some(text)
}

const NO_LIMITS: &str = "The campaign has no confirmed limits, so no incidents can be found. Ask \
                         your user for them and set them with set_sla.";

async fn get_job_status(
    service: &Service,
    context: &AuthContext,
    arguments: &Arguments<'_>,
) -> Result<Value> {
    let id: RunId = arguments.id("run")?;
    let (run, files, script) = service.run(context, id).await?;
    let pictures = service.run_pictures(context, id).await?;
    let analysis = service.analysis_state(context, id).await?;
    let campaign = service.campaign(context, run.campaign).await?;

    let counting = || files.iter().filter(|file| !file.left_out);
    let has = |kind: FileKind| counting().any(|file| file.kind == kind);
    let mut missing: Vec<String> = counting().filter_map(missing_for).collect();
    if !has(FileKind::Jtl) {
        missing.push("The run has no JTL. Send one with upload_file.".to_owned());
    }
    missing.extend(script.as_ref().and_then(missing_for_script));
    match analysis {
        Some(ReadingState::Failed) => missing.push(
            "The analysis failed on the server. Try again with set_file_settings and nothing but \
             the JTL."
                .to_owned(),
        ),
        Some(ReadingState::Refused) => {
            missing.push("The files hold no results that can be analyzed.".to_owned());
        }
        Some(ReadingState::Waiting | ReadingState::Reading | ReadingState::Read) | None => {}
    }
    let of_files = counting().filter_map(|file| file.reading);
    let of_script = script.as_ref().map(|script| script.state);
    let working = of_files.chain(of_script).chain(analysis).any(is_working)
        // Everything is read, and the analysis is about to be asked for.
        || (missing.is_empty() && analysis.is_none());

    if !campaign.sla.is_some_and(|sla| sla.confirmed) {
        if missing.is_empty() && !working {
            // Also here, so that nobody sends a file twice.
            let there = files.iter().chain(&pictures);
            let there = there.map(|it| format!("{} ({} bytes, {})", it.name, it.size, it.id));
            let there: Vec<_> = there.collect();
            let there = there.join(", ");
            return Err(Failure::Refused(format!(
                "{NO_LIMITS} The run has these files, and all are read: {there}."
            )));
        }
        missing.push(NO_LIMITS.to_owned());
    }
    let mut notes = Vec::new();
    if !has(FileKind::Jmx) {
        notes.push(
            "There is no JMX, so requests are only grouped by their label. Send one with \
             upload_file if you have it."
                .to_owned(),
        );
    }
    for file in counting() {
        let is_guessed = match &file.outcome {
            Some(ReadOutcome::Jtl(report)) => report.zone_guessed,
            Some(ReadOutcome::Log(report)) => report.zone_guessed,
            Some(ReadOutcome::Metrics(report)) => {
                report.without_zone && file.settings.timezone.is_none()
            }
            _ => false,
        };
        if is_guessed {
            notes.push(format!(
                "File {}: its times have no timezone and were read as UTC. Set timezone with \
                 set_file_settings if that is wrong.",
                file.id
            ));
        }
    }
    Ok(json!({
        "run": id,
        "campaign": run.campaign,
        "done": missing.is_empty() && !working,
        "working": working,
        "missing": missing,
        "notes": notes,
        "files": files.iter().map(about).collect::<Vec<_>>(),
        "pictures": pictures.iter().map(about).collect::<Vec<_>>(),
        "script": script.map(|script| json!({
            "state": script.state.as_str(), "refusal": script.refusal,
        })),
        "analysis": analysis.map(ReadingState::as_str),
    }))
}

#[cfg(test)]
mod tests {
    use std::process::Command;

    use super::*;

    #[test]
    fn a_shell_reads_a_quoted_path_as_it_was() {
        for path in [
            "/tmp/plain.jtl",
            r#"/tmp/it's a "big" run/$(date) `id` \ $HOME;&*.jtl"#,
            "-n '' '",
        ] {
            let line = format!("printf %s {}", quoted(path));
            let said = Command::new("sh").args(["-c", &line]).output().unwrap();
            assert_eq!(String::from_utf8(said.stdout).unwrap(), path);
        }
    }

    #[test]
    fn the_script_is_valid_and_names_no_token() {
        let text = script("https://red.example.com", FileId(7), "/tmp/it's.jtl", 9);
        let checked = Command::new("sh").args(["-n", "-c", &text]).status();
        assert!(checked.unwrap().success(), "{text}");
        assert!(!text.contains("redthread_"));
        assert!(text.contains("url='https://red.example.com/api/files/"));
        assert!(text.contains("bs=8388608 "));
    }
}
