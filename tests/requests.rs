//! What a person asks of their AI: who gets it, what each claim may do, and what an open board
//! hears of it.

use redthread_core::Role;
use redthread_tests::desk::Desk;
use redthread_tests::{Client, Events, Reply};
use serde_json::{Value, json};
use sqlx::PgPool;
use sqlx::postgres::{PgConnectOptions, PgPoolOptions};
use uuid::Uuid;

fn new_id() -> String {
    Uuid::new_v4().to_string()
}

/// An editor with a card that the team sees and one that only they see, and an agent of theirs.
struct Case {
    desk: Desk,
    campaign: String,
    card: String,
    private: String,
    agent: Client,
}

impl Case {
    async fn new(database: &PgConnectOptions) -> Self {
        let mut desk = Desk::new(database).await;
        let card = desk.add_card("The pool is too small", "internal").await;
        let private = desk.add_card("A guess", "private").await;
        let (_, token) = desk.editor.create_token("Laptop", false).await;
        Self {
            campaign: desk.campaign.rsplit('/').next().unwrap().to_owned(),
            agent: Client::agent(desk.server.address, &token),
            desk,
            card,
            private,
        }
    }

    fn path(&self) -> String {
        format!("{}/board/requests", self.desk.campaign)
    }

    async fn asked(&mut self, kind: &str, card: &str, prompt: &str) -> Reply {
        let body = json!({ "id": new_id(), "kind": kind, "card": card, "prompt": prompt });
        let path = self.path();
        self.desk.editor.send("POST", &path, Some(body)).await
    }

    /// Asks about the team's card. Gives the ID of the request.
    async fn ask(&mut self, prompt: &str) -> String {
        let card = self.card.clone();
        let reply = self.asked("ask", &card, prompt).await;
        assert_eq!(reply.status, 200, "{}", reply.body);
        let id = &reply.json()["jobs"][0]["request"]["id"];
        id.as_str().unwrap().to_owned()
    }

    async fn claim(&mut self, request: &str) -> Value {
        let asked = json!({ "request": request });
        let claimed = self.agent.tool("claim_request", asked).await.unwrap();
        claimed["claim"].clone()
    }

    async fn stop(&mut self, request: &str) -> Reply {
        let path = format!("{}/{request}/stop", self.path());
        self.desk.editor.post(&path).await
    }

    async fn work(&mut self) -> Value {
        let path = self.path();
        let reply = self.desk.editor.get(&path).await;
        assert_eq!(reply.status, 200, "{}", reply.body);
        reply.json()
    }

    async fn said(&mut self, card: &str) -> Vec<String> {
        let path = format!("{}/board/cards/{card}/messages", self.desk.campaign);
        let said = self.desk.editor.get(&path).await.json();
        let said = said.as_array().unwrap().iter();
        said.map(|one| one["body"].as_str().unwrap().to_owned())
            .collect()
    }

    fn suggestion(&self, claim: &Value) -> Value {
        json!({
            "campaign": self.campaign, "position": 2, "reason": "It was full at 14:31.",
            "how_sure": "low", "rests_on": [], "claim": claim,
            "ops": [{ "type": "edit_node", "id": self.card, "title": "The pool is full" }],
        })
    }

    /// What every tool says that is called with this claim. Each would work with a good one.
    async fn refusals(&mut self, claim: &Value) -> Vec<String> {
        let calls = [
            ("propose_ops", self.suggestion(claim)),
            ("post_message", json!({ "claim": claim, "text": "Reading" })),
            (
                "post_message",
                json!({ "claim": claim, "campaign": self.campaign, "card": self.card,
                        "text": "Late" }),
            ),
            (
                "restrict_visibility",
                json!({ "claim": claim, "campaign": self.campaign, "level": "private",
                        "item": { "type": "node", "id": self.card } }),
            ),
            (
                "complete_request",
                json!({ "claim": claim, "outcome": "done", "result": "Late" }),
            ),
        ];
        let mut found = Vec::new();
        for (tool, asked) in calls {
            found.push(self.agent.tool(tool, asked).await.unwrap_err());
        }
        found
    }
}

async fn open(client: &Client, campaign: &str) -> Events {
    let mut events = client.follow(&format!("{campaign}/board")).await;
    assert_eq!(events.soon().await.0, "board");
    // The listener may have started after the page.
    events.rest().await;
    events
}

/// As if the agents hadn't called for this long.
async fn silent_for(pool: &PgPool, time: &str) {
    sqlx::query("UPDATE agent_requests SET heard_at = heard_at - $1::text::interval")
        .bind(time)
        .execute(pool)
        .await
        .unwrap();
}

fn all_say(refusals: &[String], word: &str) {
    for refusal in refusals {
        assert!(refusal.contains(word), "{refusal}");
    }
}

#[sqlx::test(migrations = false)]
async fn one_of_two_agents_gets_a_request(_: PgPoolOptions, database: PgConnectOptions) {
    let mut case = Case::new(&database).await;
    let second = case.desk.server.start_another(&database).await;
    let (_, token) = case.desk.editor.create_token("Desktop", false).await;
    let agents = [
        case.agent.clone(),
        Client::agent(second.address, &token),
        case.agent.clone(),
        Client::agent(second.address, &token),
    ];
    for round in 0..10 {
        let request = case.ask(&format!("Why, {round}?")).await;
        let tries = agents.clone().map(|mut agent| {
            let asked = json!({ "request": request });
            tokio::spawn(async move { agent.tool("claim_request", asked).await })
        });
        let mut got = 0;
        for one in tries {
            match one.await.unwrap() {
                Ok(answer) => {
                    assert_eq!(answer["prompt"], format!("Why, {round}?"));
                    got += 1;
                }
                Err(why) => assert!(why.contains("Another agent works on"), "{why}"),
            }
        }
        assert_eq!(got, 1, "round {round}");
    }
}

#[sqlx::test(migrations = false)]
async fn an_answer_reaches_the_open_board(options: PgPoolOptions, database: PgConnectOptions) {
    let mut case = Case::new(&database).await;
    let ben = case.desk.member("ben", Role::Edit).await;
    let campaign = case.desk.campaign.clone();
    let card = case.card.clone();
    let mut page = open(&case.desk.editor, &campaign).await;
    let mut other = open(&ben, &campaign).await;
    let work = case.work().await;
    assert_eq!(work["connected"], false);
    assert_eq!(work["listening"], false);
    assert!(work["last_call"].is_null());

    let request = case.ask("Why is it slow?").await;
    let news = page.soon().await.1;
    assert_eq!(
        (&news["work"], &news["talk"]),
        (&json!(true), &json!([card]))
    );
    // A colleague only hears of the question itself, which is in the discussion.
    let news = other.soon().await.1;
    assert_eq!(
        (&news["work"], &news["talk"]),
        (&json!(false), &json!([card]))
    );

    let waiting = case.agent.tool("list_requests", json!({})).await.unwrap();
    assert_eq!(waiting["requests"][0]["id"], request);
    assert_eq!(waiting["requests"][0]["status"], "queued");
    assert_eq!(waiting["requests"][0]["campaign"], case.campaign);
    let claim = case.claim(&request).await;
    assert_eq!(page.soon().await.1["work"], true);
    let asked = json!({ "claim": claim, "text": "Reading the log" });
    case.agent.tool("post_message", asked).await.unwrap();
    assert_eq!(page.soon().await.1["work"], true);
    let work = case.work().await;
    assert_eq!(work["connected"], true);
    assert_eq!(work["listening"], true);
    let job = &work["jobs"][0];
    assert_eq!(job["steps"], json!(["Reading the log"]));
    assert_eq!(job["request"]["status"], "claimed");
    assert!(job["started"].is_i64() && job["result"].is_null());
    assert_eq!(other.rest().await, []);

    let asked = case.suggestion(&claim);
    let suggested = case.agent.tool("propose_ops", asked).await.unwrap();
    let pool = options.connect_with(database).await.unwrap();
    let kept: Vec<Uuid> = sqlx::query_scalar("SELECT proposals FROM agent_requests")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(json!(kept), json!([suggested["suggestion"]]));
    page.rest().await;
    other.rest().await;

    let asked = json!({
        "claim": claim, "outcome": "done", "result": "The pool was empty.", "model": "some-model-3",
    });
    let answer = case.agent.tool("complete_request", asked).await.unwrap();
    assert_eq!(answer["in_discussion"], true);
    let news = page.soon().await.1;
    assert_eq!(
        (&news["work"], &news["talk"]),
        (&json!(true), &json!([card]))
    );
    assert_eq!(other.soon().await.1["work"], false);
    assert_eq!(
        case.said(&card).await,
        ["Why is it slow?", "The pool was empty."]
    );
    let path = format!("{campaign}/board/cards/{card}/messages");
    let said = case.desk.editor.get(&path).await.json();
    assert_eq!(said[1]["actor"]["type"], "agent");
    assert_eq!(said[1]["actor"]["model"], "some-model-3");
    let job = &case.work().await["jobs"][0];
    assert_eq!(job["request"]["status"], "done");
    assert_eq!(job["result"], "The pool was empty.");
    all_say(&case.refusals(&claim).await, "finished already");

    // One that failed says why to the person who asked, and to nobody else.
    let request = case.ask("And now?").await;
    let claim = case.claim(&request).await;
    let asked = json!({ "claim": claim, "outcome": "failed", "result": "There is no log." });
    let answer = case.agent.tool("complete_request", asked).await.unwrap();
    assert_eq!(answer["in_discussion"], false);
    let job = &case.work().await["jobs"][0];
    assert_eq!(job["request"]["status"], "failed");
    assert_eq!(job["result"], "There is no log.");
    assert_eq!(case.said(&card).await.len(), 3);

    // Listening ends a minute after the last call, and connected some minutes after it.
    sqlx::query("UPDATE mcp_tokens SET last_used_at = now() - interval '61 seconds'")
        .execute(&pool)
        .await
        .unwrap();
    let work = case.work().await;
    assert_eq!(
        (&work["connected"], &work["listening"]),
        (&json!(true), &json!(false))
    );
    assert!(work["last_call"].is_i64());
    sqlx::query("UPDATE mcp_tokens SET last_used_at = now() - interval '6 minutes'")
        .execute(&pool)
        .await
        .unwrap();
    assert_eq!(case.work().await["connected"], false);
}

#[sqlx::test(migrations = false)]
async fn a_stopped_request_takes_nothing_more(_: PgPoolOptions, database: PgConnectOptions) {
    let mut case = Case::new(&database).await;
    let card = case.card.clone();
    let request = case.ask("Why?").await;
    let claim = case.claim(&request).await;
    let reply = case.stop(&request).await;
    assert_eq!(reply.status, 200, "{}", reply.body);
    assert_eq!(reply.json()["jobs"], json!([]));
    let mut page = open(&case.desk.editor, &case.desk.campaign.clone()).await;
    all_say(
        &case.refusals(&claim).await,
        "Your user stopped this request",
    );
    let asked = json!({ "request": request });
    let why = case.agent.tool("claim_request", asked).await.unwrap_err();
    assert!(why.contains("stopped"), "{why}");
    assert_eq!(page.rest().await, []);
    assert_eq!(case.said(&card).await, ["Why?"]);
    let open = case.agent.tool("list_requests", json!({})).await.unwrap();
    assert_eq!(open["requests"], json!([]));
    // Twice is as once.
    assert_eq!(case.stop(&request).await.status, 200);

    // One that waits leaves the line too, and one that is finished stays.
    let waits = case.ask("And why?").await;
    assert_eq!(case.stop(&waits).await.json()["jobs"], json!([]));
    let done = case.ask("Once more?").await;
    let claim = case.claim(&done).await;
    let asked = json!({ "claim": claim, "outcome": "done", "result": "So." });
    case.agent.tool("complete_request", asked).await.unwrap();
    let jobs = case.stop(&done).await.json()["jobs"].clone();
    assert_eq!(jobs[0]["request"]["status"], "done");
}

#[sqlx::test(migrations = false)]
async fn a_silent_agent_loses_its_request(options: PgPoolOptions, database: PgConnectOptions) {
    let mut case = Case::new(&database).await;
    let pool = options.connect_with(database).await.unwrap();
    let (_, token) = case.desk.editor.create_token("Desktop", false).await;
    let mut second = Client::agent(case.desk.server.address, &token);
    let request = case.ask("Why?").await;
    let asked = json!({ "request": request });
    let old = case.claim(&request).await;
    let step = json!({ "claim": old, "text": "Reading" });
    case.agent.tool("post_message", step.clone()).await.unwrap();

    silent_for(&pool, "9 minutes").await;
    second
        .tool("claim_request", asked.clone())
        .await
        .unwrap_err();
    // Also a call that is refused for another reason keeps it.
    let mut wrong = case.suggestion(&old);
    wrong["ops"][0]["title"] = json!("a".repeat(300));
    let why = case.agent.tool("propose_ops", wrong).await.unwrap_err();
    assert!(why.contains("200 characters"), "{why}");
    silent_for(&pool, "9 minutes").await;
    second
        .tool("claim_request", asked.clone())
        .await
        .unwrap_err();

    // It waits in line again, and while nobody took it, its agent can come back.
    silent_for(&pool, "2 minutes").await;
    let job = case.work().await["jobs"][0].clone();
    assert_eq!(job["request"]["status"], "queued");
    assert_eq!((&job["started"], &job["steps"]), (&Value::Null, &json!([])));
    case.agent.tool("post_message", step).await.unwrap();
    assert_eq!(case.work().await["jobs"][0]["request"]["status"], "claimed");

    silent_for(&pool, "11 minutes").await;
    let new = second.tool("claim_request", asked).await.unwrap()["claim"].clone();
    assert_ne!(old, new);
    all_say(
        &case.refusals(&old).await,
        "another agent took this request over",
    );
    // A number belongs to the token that got it.
    all_say(&case.refusals(&new).await, "no such claim");
    all_say(&case.refusals(&json!(987_654)).await, "no such claim");
    let step = json!({ "claim": new, "text": "Reading it again" });
    second.tool("post_message", step).await.unwrap();
    let steps = case.work().await["jobs"][0]["steps"].clone();
    assert_eq!(steps, json!(["Reading it again"]));
}

#[sqlx::test(migrations = false)]
async fn a_request_is_only_for_the_one_who_asked(_: PgPoolOptions, database: PgConnectOptions) {
    let mut case = Case::new(&database).await;
    let path = case.path();
    let request = case.ask("Is it Ben's change?").await;
    let claim = case.claim(&request).await;
    for (name, role) in [("ben", Role::Edit), ("admin", Role::Admin)] {
        let mut other = case.desk.member(name, role).await;
        let reply = other.get(&path).await;
        assert_eq!((reply.status, &reply.json()["jobs"]), (200, &json!([])));
        let stop = |request: &str| format!("{path}/{request}/stop");
        let [found, unknown] = [
            other.post(&stop(&request)).await,
            other.post(&stop(&new_id())).await,
        ];
        assert_eq!(found.status, 404);
        assert_eq!(found.body, unknown.body);

        let (_, token) = other.create_token("Theirs", false).await;
        let mut agent = Client::agent(case.desk.server.address, &token);
        let open = agent.tool("list_requests", json!({})).await.unwrap();
        assert_eq!(open["requests"], json!([]));
        let mut take = async |request: &str| {
            let asked = json!({ "request": request });
            agent.tool("claim_request", asked).await.unwrap_err()
        };
        assert_eq!(take(&request).await, take(&new_id()).await);
        let step = |claim: &Value| json!({ "claim": claim, "text": "Reading" });
        let found = agent.tool("post_message", step(&claim)).await;
        let unknown = agent.tool("post_message", step(&json!(987_654))).await;
        assert!(found.is_err());
        assert_eq!(found, unknown);
    }
    assert_eq!(case.work().await["jobs"][0]["steps"], json!([]));

    // Nobody asks about a card that they don't see, or without one.
    let mut ben = case.desk.member("carla", Role::Edit).await;
    let about =
        |card: &str| json!({ "id": new_id(), "kind": "ask", "card": card, "prompt": "Why?" });
    let private = case.private.clone();
    for card in [&private, &new_id()] {
        let reply = ben.send("POST", &path, Some(about(card))).await;
        assert_eq!(
            (reply.status, reply.error()),
            (422, "item_not_found".to_owned())
        );
    }
    let card = case.card.clone();
    for (kind, prompt, error) in [
        ("ask", "  ", "empty_text"),
        ("reconcile", "", "change_not_allowed"),
        ("reverify", "Why?", "change_not_allowed"),
    ] {
        assert_eq!(case.asked(kind, &card, prompt).await.error(), error);
    }
    // One recheck of a card at a time, and the same question once.
    for _ in 0..2 {
        let reply = case.asked("reverify", &card, "").await;
        assert_eq!(reply.json()["jobs"].as_array().unwrap().len(), 2);
    }
    let same = about(&card);
    for _ in 0..2 {
        let reply = case
            .desk
            .editor
            .send("POST", &path, Some(same.clone()))
            .await;
        assert_eq!(reply.json()["jobs"].as_array().unwrap().len(), 3);
    }
    assert_eq!(
        ben.send("POST", &path, Some(same)).await.error(),
        "id_in_use"
    );
}

#[sqlx::test(migrations = false)]
async fn an_answer_stays_away_from_a_card_out_of_sight(
    _: PgPoolOptions,
    database: PgConnectOptions,
) {
    let mut case = Case::new(&database).await;
    let campaign = case.desk.campaign.clone();
    let (card, path) = (case.card.clone(), case.path());
    let mut ben = case.desk.member("ben", Role::Edit).await;
    let (_, token) = ben.create_token("Ben's", false).await;
    let mut agent = Client::agent(case.desk.server.address, &token);
    let body = json!({ "id": new_id(), "kind": "reverify", "card": card, "prompt": "" });
    let asked = ben.send("POST", &path, Some(body)).await.json();
    let request = json!({ "request": asked["jobs"][0]["request"]["id"] });
    let claim = agent.tool("claim_request", request).await.unwrap()["claim"].clone();

    // Meanwhile its owner hides it.
    let hide = json!({ "batch": new_id(), "ops": [{
        "type": "set_level", "item": { "type": "node", "id": card }, "level": "private",
    }] });
    let changes = format!("{campaign}/board/changes");
    let reply = case.desk.editor.send("POST", &changes, Some(hide)).await;
    assert_eq!(reply.status, 200, "{}", reply.body);
    let say = json!({ "claim": claim, "campaign": case.campaign, "card": card, "text": "Hello" });
    agent.tool("post_message", say).await.unwrap_err();
    let done = json!({ "claim": claim, "outcome": "done", "result": "It still holds." });
    let answer = agent.tool("complete_request", done).await.unwrap();
    assert_eq!(answer["in_discussion"], false);
    assert_eq!(case.said(&card).await, Vec::<String>::new());
    let job = &ben.get(&path).await.json()["jobs"][0];
    assert_eq!(job["result"], "It still holds.");

    // Whoever may only look now has no requests any more, and neither has their agent.
    let operator = &case.desk.server.operator;
    let less = operator.set_role("ben@example.com", "editor's workspace", Role::View);
    less.await.unwrap();
    assert_eq!(ben.get(&path).await.error(), "forbidden");
}

#[sqlx::test(migrations = false)]
async fn a_waiting_agent_hears_of_a_question_at_once(_: PgPoolOptions, database: PgConnectOptions) {
    let mut case = Case::new(&database).await;
    let none = case
        .agent
        .tool("wait_for_request", json!({ "seconds": 0 }))
        .await;
    assert_eq!(none.unwrap()["requests"], json!([]));

    let (_, token) = case.desk.editor.create_token("Waiting", false).await;
    let mut waiting = Client::agent(case.desk.server.address, &token);
    let (heard, asked) = tokio::join!(
        async {
            let heard = waiting.tool("wait_for_request", json!({})).await.unwrap();
            (heard, std::time::Instant::now())
        },
        async {
            tokio::time::sleep(std::time::Duration::from_millis(1500)).await;
            (case.ask("Is it the pool?").await, std::time::Instant::now())
        },
    );
    assert!(heard.1.duration_since(asked.1).as_secs() < 3);
    assert_eq!(heard.0["requests"][0]["id"], json!(asked.0));

    // It knows the board when it starts.
    let request = json!({ "request": asked.0 });
    let claimed = waiting.tool("claim_request", request).await.unwrap();
    let board = claimed["board"].as_str().unwrap();
    // Notes aren't in it.
    assert_eq!(board, "Checkout. 1 run: Run 1.");
}
