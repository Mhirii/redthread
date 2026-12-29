//! Tools that suggest changes to a board, or decide about them. What a token may do is decided in
//! `service` and `core`. Here, a refusal becomes a sentence that says what to do instead.

use std::collections::{BTreeMap, BTreeSet};

use redthread_core::{
    Action, BatchId, CampaignId, Confidence, DrawingKind, EvidenceContent, Home, ItemId, Level,
    NodeContent, NodeId, NodeKind, Op, OpError, ProblemId, ProposalId, PublishCase, Seq, Source,
    Visibility,
};
use redthread_service::{AuthContext, DRAWING_COLUMNS, Refusal, Service, ServiceError};
use rmcp::model::JsonObject;
use serde_json::{Value, json};
use uuid::Uuid;

use crate::tools::{Arguments, Expects, Failure, Named, Result};

#[derive(Clone, Copy)]
pub(crate) enum What {
    ProposeOps,
    AddNote,
    RestrictVisibility,
    RequestPublish,
    ResolveProposal,
}

pub(crate) const TOOLS: &[Named] = &[
    Named {
        name: "propose_ops",
        what: crate::tools::What::Suggest(What::ProposeOps),
        description: "Suggests changes to a board. All ops of a call are one suggestion, which a \
                      person accepts or denies as a whole, so put a card and its links into one \
                      call, and unrelated ideas into calls of their own. Only one thing happens at \
                      once: when every op fills in something that is still open (the sentence of \
                      evidence, the time of a card, the side of a link). The answer says which it \
                      was. Read list_proposals first, and don't repeat what was denied. Nothing \
                      here publishes: use request_publish. For a note, use add_note.",
        arguments: Expects::Schema(propose_ops_schema),
    },
    Named {
        name: "add_note",
        what: crate::tools::What::Suggest(What::AddNote),
        description: "Puts a note on the board, at once. It starts private: only your user sees \
                      it, and can show it to the team in the app. For something the team should \
                      decide about, use propose_ops.",
        arguments: Expects::Schema(add_note_schema),
    },
    Named {
        name: "restrict_visibility",
        what: crate::tools::What::Suggest(What::RestrictVisibility),
        description: "Hides a problem, a card or a link from more people, at once. It can only \
                      make something less visible: public to internal (the team), or either to \
                      private (only your user, and only for what they or you added). A problem \
                      can't be private.",
        arguments: Expects::Schema(restrict_visibility_schema),
    },
    Named {
        name: "request_publish",
        what: crate::tools::What::Suggest(What::RequestPublish),
        description: "Asks to show one item to the client. You can only ask: a person checks the \
                      item and publishes it with a click in the app. A yes in the chat isn't \
                      enough. Be direct, without filler, and give all four parts. What: the exact \
                      item, and the answer tells you what the client will read. Why: the reason to \
                      show it, in one or two sentences. Impact: what it means for us, stated \
                      plainly, including who will look responsible. If it stays hidden: what the \
                      client report will miss or get wrong. Say the same in the chat. Example: \
                      Publish \"Injector 3 ran out of heap at 14:31\"? Why: it explains the 14:31 \
                      spike. Without it, the spike looks like an application problem. Impact: your \
                      team will look responsible for an invalid test window, and the client may \
                      ask for a rerun at your cost. If it stays hidden: the report can't use the \
                      results from 14:28 to 14:40, and must not blame the application for them. \
                      After a no, don't ask again, unless the item changed or new evidence was \
                      linked to it.",
        arguments: Expects::Schema(request_publish_schema),
    },
    Named {
        name: "resolve_proposal",
        what: crate::tools::What::Suggest(What::ResolveProposal),
        description: "Accepts or denies a waiting suggestion. It needs a token with the approve \
                      permission, which your user switches on in the app. It never accepts what \
                      publishes, what leaves time out of the numbers, or what replaces something \
                      that a person wrote or confirmed: only a person does, in the app.",
        arguments: Expects::Schema(resolve_proposal_schema),
    },
];

/// Those that `propose_ops` takes, with what each needs beside its type.
const OPS: &[(&str, &str)] = &[
    ("add_problem", "id, name"),
    ("rename_problem", "id, name"),
    (
        "merge_problems",
        "from, into. Moves all cards and removes from",
    ),
    (
        "add_node",
        "id, home {problem} (null for evidence, which is in no problem), content {title, body, \
         kind}. kind is one of: {type: hypothesis, runs: [run], would_settle}; {type: root_cause, \
         runs: [run]}; {type: evidence, run, time, content: what it shows}; {type: recommendation, \
         effort, values: [{what, before, after}]}; {type: change, before: run, after: run, \
         values}; {type: open_question, impact: 0 to 100, run}; {type: symptom, run, time}. A hypothesis \
         or cause starts open: link its evidence first, and suggest to confirm it in a later call",
    ),
    ("edit_node", "id, and title or body or both"),
    ("move_node", "id, home {problem}"),
    ("remove_node", "id. Removes its links too"),
    (
        "set_hypothesis",
        "id, verdict: {type: open}, {type: confirmed} or {type: ruled_out, reason}",
    ),
    (
        "set_cause",
        "id, confirmed: true or false. For a root cause",
    ),
    (
        "set_role",
        "id, role: hypothesis or root_cause. The card is open again after it",
    ),
    ("set_runs", "id, runs"),
    ("set_would_settle", "id, text"),
    (
        "set_left_out",
        "id, left_out: {run, window: {start, end}} or null. Results that don't count, once the \
         card is confirmed. Only a person accepts it",
    ),
    ("set_time", "id, time: {window: {start, end}}"),
    ("set_evidence", "id, run, content: what it shows"),
    (
        "set_recommendation",
        "id, status: open, done or worked, effort, values. Replaces all three",
    ),
    (
        "set_change",
        "id, before, after, values. Replaces all three",
    ),
    ("answer_question", "id, text"),
    (
        "add_link",
        "id, from, to, content {kind, rationale}. kinds: supports, contradicts and about (from \
         evidence to a card), causes (from a hypothesis or root cause to a symptom or hypothesis), \
         fixes (recommendation to root cause), answers (evidence to question), recurs (symptom to \
         symptom of another run), affects (change to a card), needs (card to question)",
    ),
    ("edit_link", "id, rationale"),
    (
        "set_side",
        "id, side: for, against or neither. For a link from evidence",
    ),
    ("remove_link", "id"),
];

/// Stands in front of the name that a call gives to something new.
const NEW: &str = "new:";

fn object(properties: Value, required: &[&str]) -> JsonObject {
    let mut schema = JsonObject::new();
    schema.insert("type".to_owned(), json!("object"));
    schema.insert("properties".to_owned(), properties);
    schema.insert("required".to_owned(), json!(required));
    schema.insert("additionalProperties".to_owned(), json!(false));
    schema
}

fn id(from: &str) -> Value {
    json!({ "type": "string", "format": "uuid", "description": from })
}

fn text(what: &str) -> Value {
    json!({ "type": "string", "description": what })
}

fn campaign() -> Value {
    id("The ID of a campaign, from list_projects.")
}

fn position() -> Value {
    json!({
        "type": "integer", "minimum": 0,
        "description": "The position of the board that you read, from get_board or get_node. When \
                        something you touch changes after it, the suggestion is out of date.",
    })
}

fn model() -> Value {
    text("Which AI model you are, such as its name and version. It is shown in the history.")
}

fn how_sure() -> Value {
    json!({
        "type": "string", "enum": ["low", "medium", "high"],
        "description": "How sure you are. High only when the evidence leaves no other explanation.",
    })
}

fn rests_on() -> Value {
    json!({
        "type": "array", "items": { "type": "string", "format": "uuid" },
        "description": "The IDs of the cards on the board that this rests on, usually evidence \
                        and symptoms.",
    })
}

fn item() -> Value {
    json!({
        "type": "object",
        "properties": {
            "type": { "type": "string", "enum": ["problem", "node", "link"] },
            "id": { "type": "string", "format": "uuid" },
        },
        "required": ["type", "id"],
        "additionalProperties": false,
        "description": "A problem, a card (node) or a link, with its ID from get_board or get_node.",
    })
}

fn propose_ops_schema() -> JsonObject {
    let each = OPS
        .iter()
        .map(|(name, needs)| format!("- {name}: {needs}."));
    let each = each.collect::<Vec<_>>().join("\n");
    let names: Vec<_> = OPS.iter().map(|(name, _)| name).collect();
    let ops = json!({
        "type": "array", "minItems": 1,
        "items": {
            "type": "object",
            "properties": { "type": { "type": "string", "enum": names } },
            "required": ["type"],
        },
        "description": format!(
            "The changes, in order. Each has a type and the fields listed for it.\n{each}\n\
             Something new gets a name of your choice as its id, such as \"new:pool\", and later \
             ops of the same call use that name. The answer gives the real IDs. Everything else \
             is named by its ID. Times are in milliseconds since 1970, UTC.\n\
             What evidence shows is never values, a text or a drawing that you made. It names what \
             to read, and the app reads it: {{type: file, file}} for a screenshot that upload_file sent, or {{type: \
             drawing, kind, source}}. kind is curve, log, trace, values, bars, heat, plan or code. \
             source is {{type: file, file, lines: [{{first, last}}], columns: [name], window: \
             {{start, end}}, highlight: [{{first, last}}]}} or {{type: query, sql}}, which needs \
             the run of the card, and its time {{window: {{start, end}}}} when it reads rows: the \
             same as from and to in query_run. For a curve of a metrics file, name its run, the \
             file, one of its columns (get_job_status names them), and the window to show. Say in \
             its body what it shows. Try a query with query_run first.\n{DRAWING_COLUMNS}",
        ),
    });
    object(
        json!({
            "campaign": campaign(),
            "position": position(),
            "ops": ops,
            "reason": text("Why, in one or two sentences, with the run, the time and the number."),
            "how_sure": how_sure(),
            "rests_on": rests_on(),
            "model": model(),
            "claim": crate::requests::claim(),
        }),
        &[
            "campaign", "position", "ops", "reason", "how_sure", "rests_on",
        ],
    )
}

fn add_note_schema() -> JsonObject {
    object(
        json!({
            "campaign": campaign(),
            "problem": id("The problem that the note belongs to, from get_board."),
            "title": text("Can be left out."),
            "text": text("The note."),
            "model": model(),
            "claim": crate::requests::claim(),
        }),
        &["campaign", "problem", "text"],
    )
}

fn restrict_visibility_schema() -> JsonObject {
    object(
        json!({
            "campaign": campaign(),
            "item": item(),
            "level": { "type": "string", "enum": ["internal", "private"] },
            "model": model(),
            "claim": crate::requests::claim(),
        }),
        &["campaign", "item", "level"],
    )
}

fn request_publish_schema() -> JsonObject {
    object(
        json!({
            "campaign": campaign(),
            "position": position(),
            "item": item(),
            "why": text("The reason to show it, in one or two sentences."),
            "impact": text("What it means for us, including who will look responsible."),
            "if_hidden": text("What the client report will miss or get wrong without it."),
            "how_sure": how_sure(),
            "rests_on": rests_on(),
            "model": model(),
            "claim": crate::requests::claim(),
        }),
        &[
            "campaign",
            "position",
            "item",
            "why",
            "impact",
            "if_hidden",
            "how_sure",
        ],
    )
}

fn resolve_proposal_schema() -> JsonObject {
    object(
        json!({
            "campaign": campaign(),
            "proposal": id("The ID of a suggestion, from list_proposals."),
            "accept": { "type": "boolean", "description": "True for yes, false for no." },
            "reason": text("Why you say no, in one sentence. Only for a no."),
            "model": model(),
            "claim": crate::requests::claim(),
        }),
        &["campaign", "proposal", "accept"],
    )
}

pub(crate) async fn run(
    service: &Service,
    context: &AuthContext,
    what: What,
    arguments: &Arguments<'_>,
) -> Result<Value> {
    let campaign: CampaignId = arguments.id("campaign")?;
    let board = Desk {
        service,
        context: &context
            .clone()
            .with_model(arguments.read("model")?)
            .with_claim(arguments.read("claim")?),
        campaign,
    };
    match what {
        What::ProposeOps => board.propose_ops(arguments).await,
        What::AddNote => board.add_note(arguments).await,
        What::RestrictVisibility => board.restrict_visibility(arguments).await,
        What::RequestPublish => board.request_publish(arguments).await,
        What::ResolveProposal => board.resolve_proposal(arguments).await,
    }
}

/// The board that a call is about, and who calls.
struct Desk<'a> {
    service: &'a Service,
    context: &'a AuthContext,
    campaign: CampaignId,
}

fn new_id() -> u128 {
    Uuid::new_v4().as_u128()
}

/// What an agent says about itself and its suggestion.
struct Grounds {
    position: Seq,
    how_sure: Confidence,
    rests_on: Vec<NodeId>,
}

impl Grounds {
    fn read(arguments: &Arguments<'_>) -> Result<Self> {
        Ok(Self {
            position: arguments.read("position")?,
            how_sure: arguments.read("how_sure")?,
            rests_on: arguments.read::<Option<_>>("rests_on")?.unwrap_or_default(),
        })
    }

    fn propose(
        self,
        ops: Vec<Op>,
        reason: String,
        publish_case: Option<PublishCase>,
    ) -> (ProposalId, Op) {
        let id = ProposalId(new_id());
        let op = Op::Propose {
            id,
            base_seq: self.position,
            ops,
            reason,
            publish_case,
            confidence: Some(self.how_sure),
            rests_on: self.rests_on.into_iter().collect(),
        };
        (id, op)
    }
}

impl Desk<'_> {
    async fn act(&self, action: Action) -> Result<u64, ServiceError> {
        let batch = BatchId(new_id());
        self.service
            .change_board(self.context, self.campaign, batch, action)
            .await
    }

    async fn propose_ops(&self, arguments: &Arguments<'_>) -> Result<Value> {
        let (ops, new) = read_ops(arguments.read("ops")?)?;
        // Both ways of a call need the same arguments, so that it never depends on the board which.
        let grounds = Grounds::read(arguments)?;
        let reason: String = arguments.read("reason")?;
        if reason.trim().is_empty() {
            return Err(refused(
                "reason is empty. Say why, with the run, the time and the number.",
            ));
        }
        self.check_evidence(&ops).await?;
        let fills_in = |op: &Op| {
            matches!(
                op,
                Op::EditNode { title: None, .. } | Op::SetTime { .. } | Op::SetSide { .. }
            )
        };
        if ops.iter().all(fills_in) {
            match self.act(Action::Do(ops.clone())).await {
                Ok(position) => return Ok(json!({ "outcome": "done", "position": position })),
                // Not all of it is still open, so a person has to decide.
                Err(ServiceError::Board(OpError::NotAllowed)) => {}
                Err(error) => return Err(explained(error, "")),
            }
        }
        let (id, op) = grounds.propose(ops, reason, None);
        let position = self.act(Action::Do(vec![op])).await;
        let position = position.map_err(|error| {
            explained(
                error,
                "A suggestion can't hold one of these changes. Leave it to your user, in the app.",
            )
        })?;
        Ok(json!({
            "outcome": "waits_for_a_decision",
            "suggestion": id,
            "new": new,
            "position": position,
        }))
    }

    /// Otherwise only the card would say that there is no such picture, or no such column.
    async fn check_evidence(&self, ops: &[Op]) -> Result<()> {
        for op in ops {
            let content = match op {
                Op::SetEvidence { content, .. } => content,
                Op::AddNode { content, .. } => match &content.kind {
                    NodeKind::Evidence { content, .. } => content,
                    _ => continue,
                },
                _ => continue,
            };
            if let EvidenceContent::File { file } = content
                && !self
                    .service
                    .check_picture(self.context, self.campaign, *file)
                    .await?
            {
                return Err(refused(
                    "This file isn't a picture of this campaign that has arrived. Send a \
                     screenshot with upload_file, and run its script to the end first.",
                ));
            }
            if let EvidenceContent::Drawing {
                kind: DrawingKind::Curve,
                source: Source::File { file, columns, .. },
            } = content
            {
                self.service
                    .check_curve(self.context, self.campaign, *file, columns)
                    .await
                    .map_err(|error| explained(error, ""))?;
            }
        }
        Ok(())
    }

    async fn add_note(&self, arguments: &Arguments<'_>) -> Result<Value> {
        let problem: ProblemId = arguments.id("problem")?;
        let title: Option<String> = arguments.read("title")?;
        let id = NodeId(new_id());
        let note = Op::AddNode {
            id,
            home: Some(Home {
                problem,
                place: None,
            }),
            // Empty is private for a note.
            level: None,
            content: NodeContent {
                title: title.unwrap_or_default(),
                body: arguments.read("text")?,
                kind: NodeKind::Note,
                by_person: BTreeSet::new(),
            },
        };
        let position = self.act(Action::Do(vec![note])).await;
        let position = position.map_err(|error| explained(error, ""))?;
        Ok(json!({ "card": id, "visibility": "private", "position": position }))
    }

    async fn restrict_visibility(&self, arguments: &Arguments<'_>) -> Result<Value> {
        let item: ItemId = arguments.read("item")?;
        let level: Level = arguments.read("level")?;
        let position = self
            .act(Action::Do(vec![Op::SetLevel { item, level }]))
            .await;
        let position = position.map_err(|error| {
            explained(
                error,
                "It is already at this level or below, and this tool only hides. Leave it, or ask \
                 your user to show it to more people, in the app.",
            )
        })?;
        Ok(json!({ "item": item, "visibility": level, "position": position }))
    }

    async fn request_publish(&self, arguments: &Arguments<'_>) -> Result<Value> {
        let item: ItemId = arguments.read("item")?;
        let grounds = Grounds::read(arguments)?;
        // An empty part is refused by `core`, so a missing one is left empty here.
        let part = |name| {
            arguments
                .read::<Option<String>>(name)
                .map(Option::unwrap_or_default)
        };
        let why = part("why")?;
        let case = PublishCase {
            impact: part("impact")?,
            if_hidden: part("if_hidden")?,
        };
        let page = self.service.read_board(self.context, self.campaign).await?;
        let (public, client_reads) = match item {
            ItemId::Problem(id) => page
                .board
                .problems()
                .get(&id)
                .map(|it| (is_public(&it.visibility), json!({ "name": it.name.text }))),
            ItemId::Node(id) => page.board.nodes().get(&id).map(|it| {
                let content = &it.content;
                let reads = json!({ "title": content.title, "body": content.body });
                (is_public(&it.visibility), reads)
            }),
            ItemId::Link(id) => page.board.links().get(&id).map(|it| {
                let reads = json!({ "kind": it.content.kind, "from": it.from, "to": it.to });
                (is_public(&it.visibility), reads)
            }),
        }
        .ok_or(ServiceError::NotFound)?;
        if public {
            return Err(refused(
                "This is public already. If it changed since, the client sees the change once a \
                 person checks it in the app. There is nothing to ask for.",
            ));
        }
        let (id, op) = grounds.propose(vec![Op::Publish { item }], why, Some(case));
        let position = self.act(Action::Do(vec![op])).await;
        let position = position.map_err(|error| {
            explained(error, "Your user can only be asked for this in the app.")
        })?;
        Ok(json!({
            "outcome": "waits_for_a_decision",
            "suggestion": id,
            "client_will_read": client_reads,
            "position": position,
            "hint": "Give your user the four parts in the chat too. They check and publish it in \
                     the app.",
        }))
    }

    async fn resolve_proposal(&self, arguments: &Arguments<'_>) -> Result<Value> {
        let id: ProposalId = arguments.id("proposal")?;
        let accepted: bool = arguments.read("accept")?;
        let reason: Option<String> = arguments.read("reason")?;
        let action = if accepted {
            if reason.is_some() {
                return Err(refused("reason is only for a no. Leave it out to accept."));
            }
            Action::Accept(vec![id])
        } else {
            Action::Do(vec![Op::DecideProposal {
                id,
                accepted,
                why: reason,
                position: None,
            }])
        };
        let position = self.act(action).await.map_err(|error| {
            explained(
                error,
                "Only a person can accept what publishes something or changes which results \
                 count. Leave this one to your user, in the app.",
            )
        })?;
        let outcome = if accepted { "accepted" } else { "denied" };
        Ok(json!({ "outcome": outcome, "suggestion": id, "position": position }))
    }
}

fn is_public<T>(visibility: &Visibility<T>) -> bool {
    matches!(visibility, Visibility::Public { .. })
}

fn refused(why: &str) -> Failure {
    Failure::Refused(why.to_owned())
}

/// `not_allowed` is what to say when this tool may not do this to what is there.
fn explained(error: ServiceError, not_allowed: &str) -> Failure {
    let what_to_do = match &error {
        ServiceError::Refused(Refusal::NeedsApprove) => {
            return refused(
                "This token may not say yes or no to a suggestion. Leave the decision to your \
                 user, who can take it in the app, or switch on approve for this token there.",
            );
        }
        ServiceError::Refused(Refusal::DeniedBefore) => {
            return refused(
                "A person said no to publishing this, and nothing about it is new since. Don't ask \
                 again. If you find new evidence, link it to the card first, with propose_ops.",
            );
        }
        ServiceError::Refused(Refusal::ValuesInEvidence) => {
            return refused(
                "Evidence can't hold a text or a drawing of yours. Name the file with its lines, \
                 columns or time, or a query, and the app reads the values itself. What you \
                 conclude from it goes into the body.",
            );
        }
        // It names columns of a file that this agent may read.
        ServiceError::NoDrawing(why) => return refused(why.for_the_caller()),
        ServiceError::Board(error) => match error {
            // These have a sentence for every tool.
            OpError::NotFound | OpError::Damaged(_) => return error_of(*error),
            OpError::NotAllowed => return refused(not_allowed),
            OpError::EnteredByAPerson => {
                "Leave it as it is, or let your user decide about it in the app."
            }
            OpError::Stale => {
                "Read the board again with get_board and get_node. If it still fits, suggest it \
                 again from the new position."
            }
            OpError::FromTheFuture => "Take the position from get_board.",
            OpError::AlreadyDecidedProposal => "list_proposals has those that still wait.",
            OpError::IncompletePublishRequest => {
                "Fill in why, impact and if_hidden, each with a plain sentence."
            }
            OpError::DecidesItsOwnCard | OpError::AlreadyDecided => {
                "Add the card first. Once it is accepted, suggest the decision in another call."
            }
            OpError::PairNotAllowed => {
                "The description of ops says what each kind of link joins, and in which direction."
            }
            OpError::DuplicateLink => "Use the link that is there: get_node shows it.",
            OpError::WrongHome => {
                "Leave home out for evidence, and give the problem for every other card."
            }
            OpError::AddedBySomeoneElse | OpError::PrivateProblem => {
                "Use the level internal, or leave it."
            }
            OpError::TextTooLong => {
                "A title has at most 200 characters, a reason or another short text 500, and a \
                 body 20000."
            }
            _ => "Change that, and call again.",
        },
        _ => return Failure::Service(error),
    };
    // The errors of `core` hold no content.
    let error = error.to_string();
    let mut letters = error.chars();
    let first = letters.next().map(|first| first.to_uppercase().to_string());
    let sentence = format!("{}{}", first.unwrap_or_default(), letters.as_str());
    Failure::Refused(format!("{sentence}. {what_to_do}"))
}

fn error_of(error: OpError) -> Failure {
    Failure::Service(error.into())
}

/// Reads the ops one by one, so that the agent learns which one is wrong. Fills in what only
/// `core` decides, and gives everything new its ID.
fn read_ops(mut ops: Vec<Value>) -> Result<(Vec<Op>, BTreeMap<String, String>)> {
    if ops.is_empty() {
        return Err(refused("ops is empty. Give at least one change."));
    }
    let mut new = BTreeMap::new();
    for (at, op) in ops.iter_mut().enumerate() {
        check_type(at, op)?;
        name_new(at, op, &mut new)?;
        fill_in(op);
    }
    for (at, op) in ops.iter_mut().enumerate() {
        put_ids(at, op, &new)?;
    }
    let read = |(at, op)| {
        serde_json::from_value(op)
            .map_err(|error| Failure::Refused(format!("ops[{at}] can't be read: {error}.")))
    };
    let ops: Result<Vec<Op>> = ops.into_iter().enumerate().map(read).collect();
    Ok((ops?, new))
}

fn check_type(at: usize, op: &Value) -> Result<()> {
    let name = op["type"].as_str().unwrap_or_default();
    let instead = match name {
        _ if name == "add_node" && op["content"]["kind"]["type"] == "note" => {
            "is a note. Use add_note."
        }
        _ if OPS.iter().any(|(known, _)| *known == name) => return Ok(()),
        "publish" => "would publish. You can only ask for that, with request_publish.",
        "verify" => "is a check, which only a person can do, in the app.",
        "set_level" => "changes who sees something. To hide it, use restrict_visibility.",
        "propose" => "is a suggestion itself. Put its ops here directly.",
        "decide_proposal" => "is a decision. Use resolve_proposal.",
        "write_paragraph" | "remove_paragraph" => {
            "changes the report, which no suggestion can do. Its text follows the cards."
        }
        _ => "has no type that this tool knows. The description of ops lists them.",
    };
    Err(Failure::Refused(format!("ops[{at}] {instead}")))
}

/// Something new is only ever named by the call. An ID of the agent's own could be one that is in
/// use where its user can't see it, and the refusal would tell.
fn name_new(at: usize, op: &mut Value, new: &mut BTreeMap<String, String>) -> Result<()> {
    if !matches!(
        op["type"].as_str(),
        Some("add_problem" | "add_node" | "add_link")
    ) {
        return Ok(());
    }
    let id = Uuid::new_v4().to_string();
    match &op["id"] {
        Value::Null => op["id"] = json!(id),
        Value::String(name) if name.starts_with(NEW) => {
            if new.insert(name.clone(), id).is_some() {
                return Err(Failure::Refused(format!(
                    "ops[{at}] uses a name that another op already gave. Each new thing needs its \
                     own."
                )));
            }
        }
        _ => {
            return Err(Failure::Refused(format!(
                "ops[{at}] adds something, so its id has to be a name such as \"new:pool\". The \
                 answer gives the real ID."
            )));
        }
    }
    Ok(())
}

/// Sets a field that is missing. Nothing happens to what isn't an object: reading it says why.
fn or_else(value: &mut Value, field: &str, usual: Value) {
    if let Some(fields) = value.as_object_mut()
        && fields.get(field).is_none_or(Value::is_null)
    {
        fields.insert(field.to_owned(), usual);
    }
}

fn read_by_ai(time: &mut Value) {
    if let Some(time) = time.as_object_mut() {
        // An agent can't say that a person or the data gave it.
        time.insert("source".to_owned(), json!("ai"));
    }
}

fn fill_in_shown(shown: &mut Value) {
    if let Some(source) = shown.get_mut("source")
        && source["type"] == "file"
    {
        for field in ["lines", "columns", "highlight"] {
            or_else(source, field, json!([]));
        }
    }
}

/// `core` sets the marks itself, but its types want every field.
fn fill_in(op: &mut Value) {
    let open = json!({ "type": "open" });
    match op["type"].as_str() {
        Some("add_node") => {
            let Some(content) = op.get_mut("content") else {
                return;
            };
            or_else(content, "body", json!(""));
            or_else(content, "by_person", json!([]));
            let Some(kind) = content.get_mut("kind") else {
                return;
            };
            if let Some(time) = kind.get_mut("time") {
                read_by_ai(time);
            }
            let usual: &[(&str, Value)] = match kind["type"].as_str() {
                Some("symptom") => &[("consequences", json!([]))],
                Some("evidence") => &[("strokes", json!([])), ("body_by", open)],
                Some("hypothesis") => &[("status", open), ("would_settle", json!(""))],
                Some("recommendation") => &[
                    ("status", json!("open")),
                    ("effort", json!("")),
                    ("values", json!([])),
                ],
                Some("change") => &[("values", json!([]))],
                _ => &[],
            };
            for (field, usual) in usual {
                or_else(kind, field, usual.clone());
            }
            if let Some(shown) = kind.get_mut("content") {
                fill_in_shown(shown);
            }
        }
        Some("set_evidence") => {
            or_else(op, "strokes", json!([]));
            if let Some(shown) = op.get_mut("content") {
                fill_in_shown(shown);
            }
        }
        Some("set_time") => {
            if let Some(time) = op.get_mut("time") {
                read_by_ai(time);
            }
        }
        Some("add_link") => {
            or_else(op, "level", json!("internal"));
            if let Some(content) = op.get_mut("content") {
                or_else(content, "rationale", json!(""));
                or_else(content, "rationale_by", open.clone());
                or_else(content, "side_by", open);
            }
        }
        _ => {}
    }
}

/// Puts the real IDs where the names are.
fn put_ids(at: usize, op: &mut Value, new: &BTreeMap<String, String>) -> Result<()> {
    let put = |value: &mut Value| {
        let Some(name) = value.as_str().filter(|name| name.starts_with(NEW)) else {
            return Ok(());
        };
        let id = new.get(name).ok_or_else(|| {
            Failure::Refused(format!(
                "ops[{at}] names something new that no op of this call adds."
            ))
        })?;
        *value = json!(id);
        Ok(())
    };
    for field in ["id", "from", "to", "into"] {
        op.get_mut(field).map_or(Ok(()), put)?;
    }
    let home = op.get_mut("home").and_then(|home| home.get_mut("problem"));
    home.map_or(Ok(()), put)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sentence(ops: Value) -> String {
        match read_ops(serde_json::from_value(ops).unwrap()) {
            Err(Failure::Refused(why)) => why,
            _ => panic!("it was read"),
        }
    }

    #[test]
    fn a_short_call_is_enough() {
        let ops = json!([
            { "type": "add_problem", "id": "new:home", "name": "Login" },
            { "type": "add_node", "id": "new:idea", "home": { "problem": "new:home" },
              "content": { "title": "The pool is too small", "kind": {
                  "type": "hypothesis", "runs": [Uuid::new_v4()] } } },
            { "type": "add_node", "id": "new:proof",
              "content": { "title": "Waiting for the pool", "kind": {
                  "type": "evidence", "run": Uuid::new_v4(),
                  "time": { "window": { "start": 1, "end": 2 }, "source": "human" },
                  "content": { "type": "drawing", "kind": "log", "source": {
                      "type": "file", "file": Uuid::new_v4() } } } } },
            { "type": "add_link", "from": "new:proof", "to": "new:idea",
              "content": { "kind": "supports" } },
        ]);
        let Ok((ops, new)) = read_ops(serde_json::from_value(ops).unwrap()) else {
            panic!("it wasn't read");
        };
        assert_eq!(new.len(), 3);
        let written = serde_json::to_value(&ops).unwrap();
        assert_eq!(written[1]["home"]["problem"], new["new:home"].as_str());
        assert_eq!(written[2]["content"]["kind"]["time"]["source"], "ai");
        assert_eq!(written[3]["from"], new["new:proof"].as_str());
        assert_eq!(written[3]["to"], new["new:idea"].as_str());
    }

    #[test]
    fn what_has_a_tool_of_its_own_is_sent_there() {
        for (op, tool) in [
            (json!({ "type": "publish" }), "request_publish"),
            (json!({ "type": "verify" }), "only a person"),
            (json!({ "type": "set_level" }), "restrict_visibility"),
            (json!({ "type": "decide_proposal" }), "resolve_proposal"),
            (
                json!({ "type": "add_node", "content": { "kind": { "type": "note" } } }),
                "add_note",
            ),
            (json!({ "type": "restore" }), "description of ops"),
            (json!("publish"), "description of ops"),
        ] {
            let why = sentence(json!([op]));
            assert!(why.contains(tool), "{why}");
        }
    }

    #[test]
    fn names_are_given_once_and_before_use() {
        let add = |id: Value| json!({ "type": "add_problem", "id": id, "name": "Login" });
        let why = sentence(json!([add(json!(Uuid::new_v4()))]));
        assert!(why.contains("new:pool"), "{why}");
        let why = sentence(json!([add(json!("new:a")), add(json!("new:a"))]));
        assert!(why.contains("already gave"), "{why}");
        let why = sentence(json!([{ "type": "remove_node", "id": "new:a" }]));
        assert!(why.contains("no op of this call adds"), "{why}");
        let why = sentence(json!([add(json!("new:a")), { "type": "edit_link" }]));
        assert!(why.starts_with("ops[1] can't be read"), "{why}");
    }
}
