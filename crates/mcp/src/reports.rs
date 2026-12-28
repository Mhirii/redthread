//! The tools for the report of a campaign, in the version for the team.

use redthread_core::{BatchId, CampaignId, OpError, ParagraphId, ReportVersion};
use redthread_service::{
    AuthContext, ReportWords, Service, ServiceError, StoredReport, StoredSection, Table, Wording,
};
use rmcp::model::JsonObject;
use serde::Deserialize;
use serde_json::{Value, json};
use uuid::Uuid;

use crate::setup::schema;
use crate::tools::{Argument, Arguments, Expects, Failure, Named, Result};

#[derive(Clone, Copy)]
pub(crate) enum What {
    GetReportContext,
    SaveReport,
}

pub(crate) const TOOLS: &[Named] = &[
    Named {
        name: "get_report_context",
        what: crate::tools::What::Reports(What::GetReportContext),
        description: "The report of a campaign for the team: each paragraph with the cards that it \
                      rests on, the results as tables, and without_cause: broken limits that no \
                      confirmed cause explains. It holds only what is confirmed on the board. \
                      Without paragraphs, it isn't written yet: use save_report. updates says how \
                      many paragraphs an update would write.",
        arguments: Expects::Known(&[Argument::Campaign]),
    },
    Named {
        name: "save_report",
        what: crate::tools::What::Reports(What::SaveReport),
        description: "Writes the report of a campaign for the team, or brings it up to date, from \
                      what is confirmed on the board. With wording, it only changes the words of \
                      paragraphs that are there. Keep every name, number and time, and add nothing \
                      that its cards don't say. A paragraph that a person edited stays theirs. The \
                      version for the client is made in the app.",
        arguments: Expects::Schema(save_report_schema),
    },
];

fn save_report_schema() -> JsonObject {
    let wording = json!({
        "type": "array",
        "items": {
            "type": "object",
            "properties": {
                "paragraph": {
                    "type": "string", "format": "uuid",
                    "description": "The ID of a paragraph, from get_report_context.",
                },
                "text": { "type": "string", "description": "What it says from now on." },
            },
            "required": ["paragraph", "text"],
            "additionalProperties": false,
        },
        "description": "Better words for paragraphs. All of them are changed, or none. Leave it \
                        out to write the report or to bring it up to date.",
    });
    schema(
        json!({
            "campaign": {
                "type": "string", "format": "uuid",
                "description": "The ID of a campaign, from list_projects.",
            },
            "wording": wording,
            "timezone": {
                "type": "string",
                "description": "Where your user is, such as Europe/Zurich, for the times in the \
                                report. It counts the first time only. UTC when left out.",
            },
            "model": {
                "type": "string",
                "description": "Which AI model you are, such as its name and version. It is shown \
                                in the history.",
            },
        }),
        &["campaign"],
    )
}

#[derive(Deserialize)]
struct Reworded {
    paragraph: Uuid,
    text: String,
}

pub(crate) async fn run(
    service: &Service,
    context: &AuthContext,
    what: What,
    arguments: &Arguments<'_>,
    words: Option<&ReportWords>,
) -> Result<Value> {
    let words = words.ok_or(ServiceError::Internal(
        "a sentence of the report is missing",
    ))?;
    let campaign: CampaignId = arguments.id("campaign")?;
    match what {
        What::GetReportContext => {
            let version = ReportVersion::Internal;
            let report = service.report(context, campaign, version, words).await?;
            Ok(shown(report))
        }
        What::SaveReport => {
            let context = context.clone().with_model(arguments.read("model")?);
            save(service, &context, campaign, arguments, words).await
        }
    }
}

async fn save(
    service: &Service,
    context: &AuthContext,
    campaign: CampaignId,
    arguments: &Arguments<'_>,
    words: &ReportWords,
) -> Result<Value> {
    let batch = BatchId(Uuid::new_v4().as_u128());
    let version = ReportVersion::Internal;
    let wording: Option<Vec<Reworded>> = arguments.read("wording")?;
    let wording = wording.unwrap_or_default();
    let position = if wording.is_empty() {
        let zone: Option<String> = arguments.read("timezone")?;
        let zone = zone.as_deref().unwrap_or("UTC");
        service
            .write_report(context, campaign, batch, version, zone, words)
            .await
    } else {
        if wording.iter().any(|it| it.text.trim().is_empty()) {
            return Err(Failure::Refused("A paragraph needs a text.".to_owned()));
        }
        let own = wording.into_iter().map(|it| {
            let id = ParagraphId(it.paragraph.as_u128());
            (id, Wording::Own(it.text))
        });
        service
            .word_paragraphs(context, campaign, batch, version, own.collect(), words)
            .await
    };
    let position = position.map_err(|error| match error {
        ServiceError::Board(OpError::EnteredByAPerson) => Failure::Refused(
            "A person edited one of these paragraphs, so it is theirs, and nothing was changed. \
             get_report_context marks it with edited. Leave it out, or tell your user what you \
             would write."
                .to_owned(),
        ),
        ServiceError::UnknownTimezone => {
            Failure::Refused("timezone must be a name such as Europe/Zurich.".to_owned())
        }
        error => error.into(),
    })?;
    let report = service.report(context, campaign, version, words).await?;
    Ok(json!({
        "position": position,
        "paragraphs": report.sections.iter().map(|it| it.sentences.len()).sum::<usize>(),
        "without_cause": names(&report),
        "hint": "Your user reads it on the report page of the campaign, and can edit it there.",
    }))
}

fn names(report: &StoredReport) -> Vec<&str> {
    report
        .without_cause
        .iter()
        .map(|it| it.name.as_str())
        .collect()
}

fn shown(report: StoredReport) -> Value {
    let without_cause = report.without_cause.iter();
    let without_cause = without_cause.map(|it| json!({ "name": it.name, "card": it.card }));
    json!({
        "title": report.title,
        "sections": report.sections.iter().map(section).collect::<Vec<_>>(),
        "new_runs": report.new_runs,
        "updates": report.updates,
        "without_cause": without_cause.collect::<Vec<_>>(),
    })
}

fn section(section: &StoredSection) -> Value {
    let paragraphs = section.sentences.iter().map(|it| {
        json!({
            "id": it.id,
            "text": it.text,
            "rests_on": it.rests_on,
            "edited": it.is_edited,
            "instead": it.instead,
        })
    });
    json!({
        "place": section.place,
        "heading": section.heading,
        "paragraphs": paragraphs.collect::<Vec<_>>(),
        "tables": section.tables.iter().map(table).collect::<Vec<_>>(),
    })
}

fn table(table: &Table) -> Value {
    let rows = table.rows.iter().map(|row| {
        let cells = row.iter().map(|it| {
            if it.is_over {
                json!({ "text": it.text, "over": true })
            } else {
                json!(it.text)
            }
        });
        cells.collect::<Vec<_>>()
    });
    json!({
        "columns": table.columns.iter().map(|it| &it.name).collect::<Vec<_>>(),
        "rows": rows.collect::<Vec<_>>(),
        "note": table.note,
    })
}
