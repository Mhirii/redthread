//! An AI agent suggests, fills in what is open, and decides when its token may. Everything it does
//! goes through the tools. The people around it use the app.

use redthread_core::{
    Action, Actor, Batch, BatchId, CampaignId, OpError, Role, Timestamp, change as core_change,
};
use redthread_service::{Refusal, ServiceError};
use redthread_testgen::{Scenario, generate};
use redthread_tests::desk::Desk;
use redthread_tests::{Client, PASSWORD};
use serde_json::{Value, json};
use sqlx::postgres::{PgConnectOptions, PgPoolOptions};
use uuid::Uuid;

fn new_id() -> String {
    Uuid::new_v4().to_string()
}

fn last(path: &str) -> &str {
    path.rsplit('/').next().unwrap()
}

fn node(id: &str) -> Value {
    json!({ "type": "node", "id": id })
}

/// A board with a problem of the editor, and two agents that act for them.
struct Case {
    desk: Desk,
    campaign: String,
    run: String,
    problem: String,
    /// May not decide.
    plain: Client,
    approving: Client,
    approving_token: String,
}

impl Case {
    async fn new(database: &PgConnectOptions) -> Self {
        let mut desk = Desk::new(database).await;
        let (_, plain) = desk.editor.create_token("Plain", false).await;
        let (id, approving_token) = desk.editor.create_token("Approving", false).await;
        let body = json!({ "approve": true });
        let path = format!("/api/tokens/{id}");
        let reply = desk.editor.send("PUT", &path, Some(body)).await;
        assert_eq!(reply.status, 204);
        let server = desk.server.address;
        let (campaign, run) = (last(&desk.campaign).to_owned(), last(&desk.run).to_owned());
        let mut case = Self {
            desk,
            campaign,
            run,
            problem: new_id(),
            plain: Client::agent(server, &plain),
            approving: Client::agent(server, &approving_token),
            approving_token,
        };
        let problem = case.problem.clone();
        case.edit(json!([{ "type": "add_problem", "id": problem, "name": "Login" }]))
            .await;
        case
    }

    /// What the editor does in the app.
    async fn edit(&mut self, ops: Value) {
        change(&mut self.desk.editor, &self.desk.campaign, ops).await;
    }

    async fn accept_in_the_app(&mut self, suggestion: &Value) {
        let body = json!({ "batch": new_id(), "accept": [suggestion] });
        let path = format!("{}/board/changes", self.desk.campaign);
        let reply = self.desk.editor.send("POST", &path, Some(body)).await;
        assert_eq!(reply.status, 200, "{}", reply.body);
    }

    async fn deny_in_the_app(&mut self, suggestion: &Value) {
        self.edit(json!([{ "type": "decide_proposal", "id": suggestion, "accepted": false }]))
            .await;
    }

    /// Of the editor, in the problem.
    async fn hypothesis(&mut self, title: &str, level: &str, left_out: Value) -> String {
        let id = new_id();
        let add = json!([{
            "type": "add_node", "id": id, "level": level,
            "home": { "problem": self.problem, "place": null },
            "content": { "title": title, "body": "", "by_person": [], "kind": {
                "type": "hypothesis", "runs": [self.run], "status": { "type": "open" },
                "would_settle": "", "left_out": left_out,
            } },
        }]);
        self.edit(add).await;
        id
    }

    async fn board(&self) -> Value {
        let mut page = self
            .desk
            .editor
            .follow(&format!("{}/board", self.desk.campaign))
            .await;
        page.soon().await.1["board"].clone()
    }

    async fn position(&mut self) -> Value {
        let ours = json!({ "campaign": self.campaign });
        self.plain.tool("get_board", ours).await.unwrap()["position"].clone()
    }

    async fn propose(&mut self, ops: Value) -> Result<Value, String> {
        let asked = json!({
            "campaign": self.campaign, "position": self.position().await, "ops": ops,
            "reason": "The pool was empty at 14:31.", "how_sure": "high", "rests_on": [],
            "model": "some-model-3",
        });
        self.plain.tool("propose_ops", asked).await
    }

    fn publishing(&self, card: &str, position: &Value) -> Value {
        json!({
            "campaign": self.campaign, "position": position, "item": node(card),
            "why": "It explains the 14:31 spike.",
            "impact": "Your team will look responsible.",
            "if_hidden": "The report blames the application.",
            "how_sure": "medium",
        })
    }

    async fn request_publish(&mut self, card: &str) -> Result<Value, String> {
        let position = self.position().await;
        let asked = self.publishing(card, &position);
        self.plain.tool("request_publish", asked).await
    }

    fn decision(&self, suggestion: &Value, accept: bool) -> Value {
        json!({ "campaign": self.campaign, "proposal": suggestion, "accept": accept })
    }

    /// As the agent that may decide.
    async fn resolve(&mut self, suggestion: &Value, accept: bool) -> Result<Value, String> {
        let asked = self.decision(suggestion, accept);
        self.approving.tool("resolve_proposal", asked).await
    }

    async fn colleague(&self) -> Client {
        let operator = &self.desk.server.operator;
        let email = "colleague@example.com";
        operator.add_user(email, PASSWORD).await.unwrap();
        let done = operator.set_role(email, "editor's workspace", Role::Edit);
        done.await.unwrap();
        let mut client = self.desk.server.client();
        assert_eq!(client.log_in(email, PASSWORD).await.status, 204);
        client
    }
}

async fn change(client: &mut Client, campaign: &str, ops: Value) {
    let body = json!({ "batch": new_id(), "ops": ops });
    let path = format!("{campaign}/board/changes");
    let reply = client.send("POST", &path, Some(body)).await;
    assert_eq!(reply.status, 200, "{ops} {}", reply.body);
}

fn evidence(id: &str, body: &str, level: &str) -> Value {
    json!({
        "type": "add_node", "id": id, "home": null, "level": level,
        "content": { "title": "Waiting for the pool", "body": body, "by_person": [], "kind": {
            "type": "evidence", "run": null, "time": null, "strokes": [],
            "content": { "type": "text", "text": "From the log" }, "body_by": { "type": "open" },
        } },
    })
}

fn supports(from: &str, to: &str, level: &str) -> Value {
    let open = json!({ "type": "open" });
    json!({
        "type": "add_link", "id": new_id(), "from": from, "to": to, "level": level,
        "content": { "kind": "supports", "rationale": "", "rationale_by": open, "side_by": open },
    })
}

#[sqlx::test(migrations = false)]
async fn an_agent_goes_from_symptoms_to_a_confirmed_cause(
    _: PgPoolOptions,
    database: PgConnectOptions,
) {
    let mut case = Case::new(&database).await;
    let data = generate(Scenario::LoginCascade, 1).unwrap();
    let desk = &mut case.desk;
    let path = format!("{}/sla/read", desk.campaign);
    let read = desk
        .editor
        .send("POST", &path, Some(json!({ "text": data.slas })));
    let rules = read.await.json()["rules"].clone();
    let path = format!("{}/sla", desk.campaign);
    assert_eq!(
        desk.editor.send("PUT", &path, Some(rules)).await.status,
        200
    );
    desk.upload("results.jtl", &data.results).await;
    desk.upload("script.jmx", &data.script).await;
    desk.server.work().await;
    let path = format!("{}/board", desk.run);
    let reply = desk
        .editor
        .send("POST", &path, Some(json!({ "batch": new_id() })));
    assert_eq!(reply.await.status, 200);

    // From here on, only tools.
    let (campaign, run) = (case.campaign.clone(), case.run.clone());
    let agent = &mut case.approving;
    let ours = json!({ "campaign": campaign });
    let board = agent.tool("get_board", ours.clone()).await.unwrap();
    let mut cards = board["cards"].as_array().unwrap().iter();
    let symptom = cards.find(|card| card["type"] == "symptom").unwrap();
    let suggested = json!({
        "campaign": campaign, "position": board["position"], "model": "some-model-3",
        "reason": "Every failure comes after a failed login.", "how_sure": "high",
        "rests_on": [symptom["id"]],
        "ops": [
            { "type": "add_node", "id": "new:cause", "home": { "problem": symptom["problem"] },
              "content": { "title": "The login ran out of connections",
                           "kind": { "type": "root_cause", "runs": [run] } } },
            { "type": "add_node", "id": "new:proof",
              "content": { "title": "Failed logins", "kind": {
                  "type": "evidence", "run": run, "content": {
                      "type": "drawing", "kind": "values",
                      "source": { "type": "query", "sql": "SELECT count(*) FROM rows" } } } } },
            { "type": "add_link", "from": "new:proof", "to": "new:cause",
              "content": { "kind": "supports", "rationale": "They fail first." } },
            { "type": "add_link", "id": "new:thread", "from": "new:cause", "to": symptom["id"],
              "content": { "kind": "causes", "rationale": "Nothing works without a login." } },
        ],
    });
    let answer = agent.tool("propose_ops", suggested).await.unwrap();
    assert_eq!(answer["outcome"], "waits_for_a_decision");
    let new = answer["new"].clone();
    let decide = |suggestion: &Value| json!({ "campaign": campaign, "proposal": suggestion, "accept": true });
    let done = agent
        .tool("resolve_proposal", decide(&answer["suggestion"]))
        .await
        .unwrap();
    assert_eq!(done["outcome"], "accepted");

    // The sentence of the evidence is still open, so nobody is asked.
    let fill = json!({
        "campaign": campaign, "position": done["position"], "reason": "It was open.",
        "how_sure": "high", "rests_on": [],
        "ops": [{ "type": "edit_node", "id": new["new:proof"], "body": "Logins fail first." }],
    });
    let done = agent.tool("propose_ops", fill).await.unwrap();
    assert_eq!(done["outcome"], "done");

    let confirm = json!({
        "campaign": campaign, "position": done["position"], "reason": "The logins fail first.",
        "how_sure": "high", "rests_on": [new["new:proof"]],
        "ops": [{ "type": "set_cause", "id": new["new:cause"], "confirmed": true }],
    });
    let answer = agent.tool("propose_ops", confirm).await.unwrap();
    agent
        .tool("resolve_proposal", decide(&answer["suggestion"]))
        .await
        .unwrap();

    let cause = json!({ "campaign": campaign, "card": new["new:cause"] });
    let cause = agent.tool("get_node", cause).await.unwrap();
    assert_eq!(cause["card"]["state"], "confirmed");
    // A confirmed root cause that leads to a symptom is a red thread.
    let mut links = cause["links"].as_array().unwrap().iter();
    let thread = links.find(|link| link["kind"] == "causes").unwrap();
    assert_eq!(thread["id"], new["new:thread"]);
    assert_eq!(thread["card"]["id"], symptom["id"]);
    let by = &cause["suggested_by"];
    assert_eq!(
        (&by["name"], &by["model"]),
        (&json!("Approving"), &json!("some-model-3"))
    );
    // Nobody checked it, and nobody but the team sees it.
    assert_eq!(cause["card"]["checked"], false);
    assert_eq!(cause["card"]["visibility"], "internal");
}

#[sqlx::test(migrations = false)]
async fn a_token_decides_only_with_approve_and_never_publishes_or_checks(
    _: PgPoolOptions,
    database: PgConnectOptions,
) {
    let mut case = Case::new(&database).await;
    let window = json!({ "run": case.run, "window": { "start": 1, "end": 2 } });
    let idea = case
        .hypothesis("The pool is too small", "internal", Value::Null)
        .await;
    let invalid = case
        .hypothesis("The injector was full", "internal", window.clone())
        .await;
    let rename = json!([{ "type": "set_would_settle", "id": idea, "text": "The size of it" }]);
    let harmless = case.propose(rename).await.unwrap()["suggestion"].clone();
    let publish = case.request_publish(&idea).await.unwrap()["suggestion"].clone();
    let leave_out = json!([{ "type": "set_left_out", "id": idea, "left_out": window }]);
    let leave_out = case.propose(leave_out).await.unwrap()["suggestion"].clone();
    // Its time counts as soon as it is confirmed.
    let confirm = json!([{
        "type": "set_hypothesis", "id": invalid, "verdict": { "type": "confirmed" },
    }]);
    let confirm = case.propose(confirm).await.unwrap()["suggestion"].clone();
    let before = case.board().await;

    // Whatever it is, and also for one that isn't there.
    for suggestion in [&harmless, &publish, &leave_out, &confirm, &json!(new_id())] {
        for accept in [true, false] {
            let asked = case.decision(suggestion, accept);
            let why = case
                .plain
                .tool("resolve_proposal", asked)
                .await
                .unwrap_err();
            assert!(why.contains("may not say yes or no"), "{why}");
        }
    }
    for suggestion in [&publish, &leave_out, &confirm] {
        let why = case.resolve(suggestion, true).await.unwrap_err();
        assert!(why.contains("Only a person can accept"), "{why}");
    }
    for (op, instead) in [
        ("publish", "request_publish"),
        ("verify", "only a person"),
        ("set_level", "restrict_visibility"),
    ] {
        let ops = json!([{ "type": op, "item": node(&idea), "level": "internal" }]);
        let why = case.propose(ops).await.unwrap_err();
        assert!(why.contains(instead), "{why}");
    }
    assert_eq!(case.board().await, before);

    // The same in the service, so that no other way leads around it.
    let campaign: CampaignId = case.campaign.parse().unwrap();
    let service = case.desk.server.service.clone();
    let plain = case.plain.token.clone().unwrap();
    for token in [plain, case.approving_token.clone()] {
        let context = service.authenticate_token(&token).await.unwrap();
        let act = async |action: Action| {
            let batch = BatchId(Uuid::new_v4().as_u128());
            service
                .change_board(&context, campaign, batch, action)
                .await
        };
        for op in ["publish", "verify"] {
            let ops = json!([{ "type": op, "item": node(&idea) }]);
            let done = act(Action::Do(serde_json::from_value(ops).unwrap())).await;
            assert!(
                matches!(done, Err(ServiceError::Forbidden)),
                "{op}: {done:?}"
            );
        }
        for suggestion in [&publish, &leave_out, &confirm] {
            let id = serde_json::from_value(suggestion.clone()).unwrap();
            assert!(act(Action::Accept(vec![id])).await.is_err());
        }
        if !context.may_approve() {
            let id = serde_json::from_value(harmless.clone()).unwrap();
            let no = json!([{ "type": "decide_proposal", "id": harmless, "accepted": false }]);
            let no = serde_json::from_value(no).unwrap();
            for action in [Action::Accept(vec![id]), Action::Do(no)] {
                let done = act(action).await;
                let refused = matches!(done, Err(ServiceError::Refused(Refusal::NeedsApprove)));
                assert!(refused, "{done:?}");
            }
        }
    }
    assert_eq!(case.board().await, before);

    // With approve, the rest goes. A no has its reason.
    case.resolve(&harmless, true).await.unwrap();
    let mut no = case.decision(&leave_out, false);
    no["reason"] = json!("The results are fine.");
    case.approving.tool("resolve_proposal", no).await.unwrap();
    let ours = json!({ "campaign": case.campaign });
    let listed = case.plain.tool("list_proposals", ours).await.unwrap();
    assert_eq!(listed["denied"][0]["why_not"], "The results are fine.");
}

#[sqlx::test(migrations = false)]
async fn a_request_to_publish_is_complete_and_not_repeated(
    _: PgPoolOptions,
    database: PgConnectOptions,
) {
    let mut case = Case::new(&database).await;
    let card = case
        .hypothesis("The pool is too small", "internal", Value::Null)
        .await;
    let position = case.position().await;
    for part in ["why", "impact", "if_hidden"] {
        for empty in [json!(""), json!("  "), Value::Null] {
            let mut asked = case.publishing(&card, &position);
            asked[part] = empty;
            let why = case.plain.tool("request_publish", asked).await.unwrap_err();
            assert!(
                why.contains("Fill in why, impact and if_hidden"),
                "{part}: {why}"
            );
        }
    }
    let mut asked = case.publishing(&card, &position);
    asked["item"] = Value::Null;
    case.plain.tool("request_publish", asked).await.unwrap_err();

    let first = case.request_publish(&card).await.unwrap();
    assert_eq!(first["client_will_read"]["title"], "The pool is too small");
    case.deny_in_the_app(&first["suggestion"]).await;
    let why = case.request_publish(&card).await.unwrap_err();
    assert!(why.contains("Don't ask again"), "{why}");
    // Nor through the one that may decide.
    let position = case.position().await;
    let asked = case.publishing(&card, &position);
    let same = case.approving.tool("request_publish", asked).await;
    assert_eq!(same, Err(why.clone()));

    // Evidence that only a colleague sees changes nothing, or it would tell of it.
    let mut colleague = case.colleague().await;
    let (hidden, shown) = (new_id(), new_id());
    let campaign = case.desk.campaign.clone();
    let ops = json!([
        evidence(&hidden, "", "private"),
        supports(&hidden, &card, "private")
    ]);
    change(&mut colleague, &campaign, ops).await;
    assert_eq!(case.request_publish(&card).await, Err(why.clone()));

    // New evidence does, once.
    let ops = json!([
        evidence(&shown, "", "internal"),
        supports(&shown, &card, "internal")
    ]);
    case.edit(ops).await;
    let second = case.request_publish(&card).await.unwrap();
    case.deny_in_the_app(&second["suggestion"]).await;
    assert_eq!(case.request_publish(&card).await, Err(why.clone()));

    // So does other content.
    case.edit(json!([{ "type": "edit_node", "id": card, "body": "It has 20." }]))
        .await;
    let third = case.request_publish(&card).await.unwrap();
    case.deny_in_the_app(&third["suggestion"]).await;
    assert_eq!(case.request_publish(&card).await, Err(why));
}

#[sqlx::test(migrations = false)]
async fn a_colleagues_private_card_is_as_one_that_never_was(
    _: PgPoolOptions,
    database: PgConnectOptions,
) {
    let mut case = Case::new(&database).await;
    let own = case
        .hypothesis("The pool is too small", "internal", Value::Null)
        .await;
    let (hidden, problem) = (new_id(), new_id());
    let mut colleague = case.colleague().await;
    let campaign = case.desk.campaign.clone();
    let mut card = evidence(&hidden, "", "private");
    change(
        &mut colleague,
        &campaign,
        json!([card, supports(&hidden, &own, "private")]),
    )
    .await;
    // A problem that holds nothing else is hidden with its card.
    card = json!({
        "type": "add_node", "id": new_id(), "level": "private",
        "home": { "problem": problem, "place": null },
        "content": { "title": "Mine", "body": "", "by_person": [], "kind": { "type": "note" } },
    });
    let ops = json!([{ "type": "add_problem", "id": problem, "name": "Mine" }, card]);
    change(&mut colleague, &campaign, ops).await;

    let position = case.position().await;
    let ask = |ops: Value, rests_on: Value| {
        json!({
            "campaign": case.campaign, "position": position, "ops": ops, "how_sure": "low",
            "reason": "It says so.", "rests_on": rests_on,
        })
    };
    let calls = |id: &str, problem: &str| {
        let harmless = json!([{ "type": "set_would_settle", "id": own, "text": "Its size" }]);
        let link = json!([{
            "type": "add_link", "from": id, "to": own, "content": { "kind": "supports" },
        }]);
        vec![
            (
                "propose_ops",
                ask(
                    json!([{ "type": "edit_node", "id": id, "body": "x" }]),
                    json!([]),
                ),
            ),
            (
                "propose_ops",
                ask(json!([{ "type": "remove_node", "id": id }]), json!([])),
            ),
            ("propose_ops", ask(link, json!([]))),
            ("propose_ops", ask(harmless, json!([id]))),
            (
                "add_note",
                json!({ "campaign": case.campaign, "problem": problem, "text": "x" }),
            ),
            (
                "restrict_visibility",
                json!({ "campaign": case.campaign, "item": node(id), "level": "private" }),
            ),
            ("request_publish", case.publishing(id, &position)),
        ]
    };
    let (known, unknown) = (calls(&hidden, &problem), calls(&new_id(), &new_id()));
    let mut agent = case.approving.clone();
    for ((tool, known), (_, unknown)) in known.into_iter().zip(unknown) {
        let why = agent.tool(tool, known).await.unwrap_err();
        assert!(why.contains("Nothing here has this ID"), "{tool}: {why}");
        assert_eq!(agent.tool(tool, unknown).await, Err(why), "{tool}");
    }
}

#[sqlx::test(migrations = false)]
async fn an_agent_fills_in_what_is_open_and_replaces_nothing(
    _: PgPoolOptions,
    database: PgConnectOptions,
) {
    let mut case = Case::new(&database).await;
    let (open, written) = (new_id(), new_id());
    let ops = json!([
        evidence(&open, "", "internal"),
        evidence(&written, "A person wrote this.", "internal"),
    ]);
    case.edit(ops).await;
    let say =
        |card: &str| json!([{ "type": "edit_node", "id": card, "body": "The pool is empty." }]);
    let answer = case.propose(say(&open)).await.unwrap();
    assert_eq!(answer["outcome"], "done");
    let time = json!([{
        "type": "set_time", "id": open, "time": { "window": { "start": 1, "end": 2 } },
    }]);
    assert_eq!(case.propose(time).await.unwrap()["outcome"], "done");
    let board = case.board().await;
    let content = &board["nodes"][&open]["content"];
    assert_eq!(content["body"], "The pool is empty.");
    assert_eq!(
        content["kind"]["body_by"],
        json!({ "type": "ai", "agent": "Plain" })
    );
    assert_eq!(content["kind"]["time"]["source"], "ai");

    // Over a person's words it is only a suggestion, and only a person says yes to it.
    let answer = case.propose(say(&written)).await.unwrap();
    assert_eq!(answer["outcome"], "waits_for_a_decision");
    let why = case.resolve(&answer["suggestion"], true).await.unwrap_err();
    assert!(why.contains("Only a person can replace"), "{why}");
    let board = case.board().await;
    assert_eq!(
        board["nodes"][&written]["content"]["body"],
        "A person wrote this."
    );
    case.accept_in_the_app(&answer["suggestion"]).await;
    let board = case.board().await;
    assert_eq!(
        board["nodes"][&written]["content"]["body"],
        "The pool is empty."
    );

    // What evidence shows is read by the app, never sent.
    let values = json!([{
        "type": "add_node", "id": "new:proof", "content": { "title": "Numbers", "kind": {
            "type": "evidence", "content": { "type": "text", "text": "4.2 s" } } },
    }]);
    let why = case.propose(values).await.unwrap_err();
    assert!(why.contains("the app reads the values itself"), "{why}");

    // From a position before the last change of the card.
    let old = json!({
        "campaign": case.campaign, "position": 1, "ops": [{ "type": "remove_node", "id": written }],
        "reason": "It is there twice.", "how_sure": "low", "rests_on": [],
    });
    let why = case.plain.tool("propose_ops", old).await.unwrap_err();
    assert!(why.contains("Read the board again"), "{why}");
}

#[sqlx::test(migrations = false)]
async fn a_note_starts_private_and_hiding_only_hides(_: PgPoolOptions, database: PgConnectOptions) {
    let mut case = Case::new(&database).await;
    let note = json!({ "campaign": case.campaign, "problem": case.problem, "text": "Look here." });
    let note = case.plain.tool("add_note", note).await.unwrap()["card"].clone();
    let note = note.as_str().unwrap();
    let level = |board: &Value, card: &str| board["nodes"][card]["visibility"]["level"].clone();
    assert_eq!(level(&case.board().await, note), "private");
    let colleague = case.colleague().await;
    let mut page = colleague
        .follow(&format!("{}/board", case.desk.campaign))
        .await;
    assert!(!page.soon().await.1.to_string().contains("Look here."));

    let card = case
        .hypothesis("The pool is too small", "internal", Value::Null)
        .await;
    let hide = |card: &str, level: &str| json!({ "campaign": case.campaign, "item": node(card), "level": level });
    let (more, same) = (hide(note, "internal"), hide(&card, "internal"));
    let less = hide(&card, "private");
    for asked in [more, same] {
        let why = case
            .plain
            .tool("restrict_visibility", asked)
            .await
            .unwrap_err();
        assert!(why.contains("this tool only hides"), "{why}");
    }
    case.plain.tool("restrict_visibility", less).await.unwrap();
    assert_eq!(level(&case.board().await, &card), "private");
}

#[sqlx::test(migrations = false)]
async fn only_the_report_writes_its_paragraphs(_: PgPoolOptions, database: PgConnectOptions) {
    let mut case = Case::new(&database).await;
    let paragraph = new_id();
    let write = json!({
        "type": "write_paragraph", "id": paragraph, "base_seq": 0, "version": "internal",
        "section": { "type": "summary" }, "order": 0, "text": "All is well.",
        "fixed": "All is well.", "rests_on": [],
    });
    let suggest = |ops: Value| {
        json!({
            "type": "propose", "id": new_id(), "base_seq": 1, "ops": ops, "reason": "It is so.",
            "publish_case": null,
        })
    };
    let campaign: CampaignId = case.campaign.parse().unwrap();
    let store = case.desk.server.store.clone();
    let service = case.desk.server.service.clone();

    // One that is there, and a suggestion from before this was refused.
    let open = store.open_board(campaign).await.unwrap().unwrap();
    let batch = Batch {
        id: BatchId(Uuid::new_v4().as_u128()),
        campaign,
        actor: Actor::Algorithm {
            name: "report".to_owned(),
            version: "1".to_owned(),
            started_by: None,
        },
        at: Timestamp::from_millis(1),
    };
    let mut old = suggest(json!([write]));
    // It was made after the paragraph, so nothing but this rule stands in its way.
    old["base_seq"] = json!(open.board.seq().0 + 1);
    let ops = serde_json::from_value(json!([write, old])).unwrap();
    let (board, records) = core_change(&open.board, &batch, Action::Do(ops)).unwrap();
    open.save(&board, &records).await.unwrap();
    let before = case.board().await;
    assert_eq!(before["paragraphs"][&paragraph]["fixed"], "All is well.");

    let remove = json!({ "type": "remove_paragraph", "id": paragraph });
    let path = format!("{}/board/changes", case.desk.campaign);
    for op in [&write, &remove] {
        for ops in [json!([op]), json!([suggest(json!([op]))])] {
            let body = json!({ "batch": new_id(), "ops": ops });
            let reply = case.desk.editor.send("POST", &path, Some(body)).await;
            assert_eq!(reply.error(), "change_not_allowed", "{ops}");
            let context = service
                .authenticate_token(&case.approving_token)
                .await
                .unwrap();
            let batch = BatchId(Uuid::new_v4().as_u128());
            let action = Action::Do(serde_json::from_value(ops.clone()).unwrap());
            let done = service
                .change_board(&context, campaign, batch, action)
                .await;
            let refused = matches!(done, Err(ServiceError::Board(OpError::NotAllowed)));
            assert!(refused, "{ops}: {done:?}");
        }
        let why = case.propose(json!([op])).await.unwrap_err();
        assert!(why.contains("changes the report"), "{why}");
    }
    let body = json!({ "batch": new_id(), "accept": [old["id"]] });
    let reply = case.desk.editor.send("POST", &path, Some(body)).await;
    assert_eq!(reply.error(), "change_not_allowed");
    case.resolve(&old["id"], true).await.unwrap_err();
    assert_eq!(case.board().await, before);
    case.deny_in_the_app(&old["id"]).await;
}
