//! Tools for what a person asked of their AI in the app, and for talking about a card. `service`
//! decides whose request it is and whether a claim still counts.

use std::time::Duration;

use redthread_core::{CampaignId, NodeId, OpError, RequestId};
use redthread_service::{AuthContext, ClaimError, Outcome, Request, Service, ServiceError};
use rmcp::model::JsonObject;
use serde::Deserialize;
use serde_json::{Value, json};
use uuid::Uuid;

use crate::reconciling;
use crate::setup::schema;
use crate::tools::{Arguments, Expects, Failure, Named, Result};

/// In seconds. Many clients give up on a call after a minute.
const LONGEST_WAIT: u64 = 50;

#[derive(Clone, Copy)]
pub(crate) enum What {
    ListRequests,
    WaitForRequest,
    ClaimRequest,
    CompleteRequest,
    PostMessage,
}

pub(crate) const TOOLS: &[Named] = &[
    Named {
        name: "list_requests",
        what: crate::tools::What::Requests(What::ListRequests),
        description: "What your user asked of their AI in the app and that isn't finished, from \
                      the oldest, in all campaigns. Those with the status queued wait for you: \
                      take one with claim_request. Another agent works on those with the status \
                      claimed.",
        arguments: Expects::Known(&[]),
    },
    Named {
        name: "wait_for_request",
        what: crate::tools::What::Requests(What::WaitForRequest),
        description: "Like list_requests, but answers as soon as one waits for you, or after 50 \
                      seconds with none. Call it again and again while you have nothing else to \
                      do, and what your user asks in the app reaches you at once.",
        arguments: Expects::Reading(wait_schema),
    },
    Named {
        name: "claim_request",
        what: crate::tools::What::Requests(What::ClaimRequest),
        description: "Takes a request, so that no other agent works on it. The answer has a \
                      number, claim. Send it with every later call that takes one. The kind ask \
                      is a question of your user about a card, in prompt. The kind reverify asks \
                      you to check a card again: look for what speaks for it and against it on \
                      the board and in the results, and say whether it still holds. The kind \
                      reconcile is about the whole board after new results: facts says what \
                      changed, and you suggest what follows. Say what you do with post_message, and \
                      end with complete_request. After 10 minutes without a call that has the \
                      claim, another agent can take the request over.",
        arguments: Expects::Schema(claim_request_schema),
    },
    Named {
        name: "complete_request",
        what: crate::tools::What::Requests(What::CompleteRequest),
        description: "Ends a request that you claimed. With the outcome done, result is your \
                      answer, with its evidence: the run, the time and the number. It is put into \
                      the discussion of the card, where the team reads it. Without a card, only \
                      your user sees it. With failed, result says in a sentence why you can't \
                      answer, and only your user sees it. What should change on the board isn't \
                      part of the answer: suggest it with propose_ops first.",
        arguments: Expects::Schema(complete_request_schema),
    },
    Named {
        name: "post_message",
        what: crate::tools::What::Requests(What::PostMessage),
        description: "Without a card, says what you do now for the request that you claimed, in a \
                      few words such as \"Reading the log of the injector\". Your user sees it \
                      while they wait. With campaign and card, puts a message into the discussion \
                      of that card, where everyone reads it who sees the card.",
        arguments: Expects::Schema(post_message_schema),
    },
];

fn text(what: &str) -> Value {
    json!({ "type": "string", "description": what })
}

fn id(from: &str) -> Value {
    json!({ "type": "string", "format": "uuid", "description": from })
}

fn model() -> Value {
    text("Which AI model you are, such as its name and version. It is shown with what you say.")
}

/// Also of the tools that change a board.
pub(crate) fn claim() -> Value {
    json!({
        "type": "integer",
        "description": "The number from claim_request, when you do this for a request.",
    })
}

fn wait_schema() -> JsonObject {
    let seconds = json!({
        "type": "integer", "minimum": 0, "maximum": LONGEST_WAIT,
        "description": "How long to wait at most. 50 when left out.",
    });
    schema(json!({ "seconds": seconds }), &[])
}

fn claim_request_schema() -> JsonObject {
    let request = id("The ID of a request, from list_requests.");
    schema(json!({ "request": request }), &["request"])
}

fn complete_request_schema() -> JsonObject {
    schema(
        json!({
            "claim": claim(),
            "outcome": { "type": "string", "enum": ["done", "failed"] },
            "result": text("Your answer, or why there is none."),
            "model": model(),
        }),
        &["claim", "outcome", "result"],
    )
}

fn post_message_schema() -> JsonObject {
    schema(
        json!({
            "claim": claim(),
            "campaign": id("The ID of the campaign that the card is in. Only with card."),
            "card": id("The ID of a card, from get_board. Leave it out to say what you do now."),
            "text": text("At most 200 characters without a card, and 20000 with one."),
            "model": model(),
        }),
        &["text"],
    )
}

pub(crate) async fn run(
    service: &Service,
    context: &AuthContext,
    what: What,
    arguments: &Arguments<'_>,
) -> Result<Value> {
    let context = &context
        .clone()
        .with_model(arguments.read("model")?)
        .with_claim(arguments.read("claim")?);
    match what {
        What::ListRequests => {
            let open = service.open_requests(context).await?;
            let open: Vec<_> = open.iter().map(short).collect();
            Ok(json!({ "requests": open }))
        }
        What::WaitForRequest => wait(service, context, arguments).await,
        What::ClaimRequest => {
            let request: RequestId = arguments.id("request")?;
            let (claim, found) = service.claim_request(context, request).await?;
            let mut answer = short(&found);
            answer["status"] = json!("claimed");
            answer["claim"] = json!(claim);
            answer["hint"] = json!(
                "Look at the card with get_node. Send claim with post_message, propose_ops and \
                 every other call that takes it."
            );
            let page = service.read_board(context, found.campaign).await?;
            let campaign = service.campaign(context, found.campaign).await?;
            answer["board"] = json!(crate::board::in_short(&page, &campaign.name));
            reconciling::explain(service, context, &found, &mut answer).await?;
            Ok(answer)
        }
        What::CompleteRequest => complete_request(service, context, arguments).await,
        What::PostMessage => post_message(service, context, arguments).await,
    }
}

async fn wait(
    service: &Service,
    context: &AuthContext,
    arguments: &Arguments<'_>,
) -> Result<Value> {
    let seconds: Option<u64> = arguments.read("seconds")?;
    let longest = Duration::from_secs(seconds.unwrap_or(LONGEST_WAIT).min(LONGEST_WAIT));
    let waiting = service.wait_for_requests(context, longest).await?;
    let hint = if waiting.is_empty() {
        "Nobody asked anything. Call wait_for_request again to go on waiting."
    } else {
        "Take one with claim_request."
    };
    let waiting: Vec<_> = waiting.iter().map(short).collect();
    Ok(json!({ "requests": waiting, "hint": hint }))
}

fn short(row: &Request) -> Value {
    let request = &row.request;
    json!({
        "id": request.id,
        "campaign": row.campaign,
        "kind": request.kind,
        "about": request.target,
        "prompt": request.prompt,
        "status": request.status,
        "at": request.at,
    })
}

#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
enum Ends {
    Done,
    Failed,
}

async fn complete_request(
    service: &Service,
    context: &AuthContext,
    arguments: &Arguments<'_>,
) -> Result<Value> {
    let outcome = match arguments.read("outcome")? {
        Ends::Done => Outcome::Done,
        Ends::Failed => Outcome::Failed,
    };
    let result: String = arguments.read("result")?;
    let done = service.complete_request(context, outcome, &result).await;
    let in_discussion = done.map_err(|error| explained(error, 20_000))?;
    Ok(json!({ "outcome": "finished", "in_discussion": in_discussion }))
}

async fn post_message(
    service: &Service,
    context: &AuthContext,
    arguments: &Arguments<'_>,
) -> Result<Value> {
    let said: String = arguments.read("text")?;
    if arguments.read::<Option<Value>>("card")?.is_some() {
        let campaign: CampaignId = arguments.id("campaign")?;
        let card: NodeId = arguments.id("card")?;
        let message = redthread_core::MessageId(Uuid::new_v4().as_u128());
        let done = service.say(context, campaign, card, message, said).await;
        done.map_err(|error| explained(error, 20_000))?;
        return Ok(json!({ "outcome": "said", "card": card }));
    }
    if arguments.read::<Option<Value>>("claim")?.is_none() {
        return Err(Failure::Refused(
            "Give either claim, to say what you do for a request, or campaign and card, to say \
             something about a card."
                .to_owned(),
        ));
    }
    let done = service.add_step(context, &said).await;
    done.map_err(|error| explained(error, 200))?;
    Ok(json!({ "outcome": "shown_to_your_user" }))
}

fn explained(error: ServiceError, most: usize) -> Failure {
    let why = match &error {
        ServiceError::Board(OpError::EmptyText) => {
            "The text or the model is empty. Say something, or leave model out.".to_owned()
        }
        ServiceError::Board(OpError::TextTooLong) => {
            format!("That is too long. The text has at most {most} characters, and model 200.")
        }
        _ => return error.into(),
    };
    Failure::Refused(why)
}

/// What to do when a claim doesn't count, for every tool that takes one.
pub(crate) fn sentence(why: ClaimError) -> &'static str {
    match why {
        ClaimError::Unknown => {
            "There is no such claim for this token. Take claim from the answer of claim_request."
        }
        ClaimError::OtherCampaign => {
            "This claim is for a request about another campaign. Leave claim out here."
        }
        ClaimError::Stopped => {
            "Your user stopped this request. Don't go on with it, and don't do its work without \
             the claim."
        }
        ClaimError::Finished => "This request is finished already. There is nothing more to do.",
        ClaimError::TakenOver => {
            "You were silent for more than 10 minutes, and another agent took this request over. \
             Leave it to that agent."
        }
        ClaimError::Busy => {
            "Another agent works on this request. Look in list_requests for one that is queued."
        }
    }
}
