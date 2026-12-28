//! Opens a board of 200 cards on a real server and prints how long its first event took, for the
//! benchmarks. Takes an empty database from `DATABASE_URL`.
#![allow(
    clippy::unwrap_used,
    reason = "it only measures, on made-up data of its own"
)]

use std::time::Instant;

use redthread_tests::desk::Desk;
use serde_json::{Value, json};
use uuid::Uuid;

const PROBLEMS: usize = 40;
const CARDS: usize = 5;

fn new_id() -> String {
    Uuid::new_v4().to_string()
}

fn problem_with_cards(run: &str) -> Vec<Value> {
    let problem = new_id();
    let mut ops = vec![
        json!({ "type": "add_problem", "id": problem, "name": "Slow checkout", "place": null }),
    ];
    let title = "The connection pool is too small for this many users";
    ops.extend((0..CARDS).map(|_| {
        json!({
            "type": "add_node", "id": new_id(), "home": { "problem": problem, "place": null },
            "level": "internal",
            "content": {
                "title": title, "body": "Every request waits for a connection.", "by_person": [],
                "kind": {
                    "type": "hypothesis", "runs": [run], "status": { "type": "open" },
                    "would_settle": "A larger pool in the next run", "left_out": null,
                },
            },
        })
    }));
    ops
}

#[tokio::main]
async fn main() {
    let database = std::env::var("DATABASE_URL").unwrap().parse().unwrap();
    let mut desk = Desk::new(&database).await;
    let run = desk.run.rsplit('/').next().unwrap().to_owned();
    for _ in 0..PROBLEMS {
        let body = json!({ "batch": new_id(), "ops": problem_with_cards(&run) });
        let path = format!("{}/board/changes", desk.campaign);
        let reply = desk.editor.send("POST", &path, Some(body)).await;
        assert_eq!(reply.status, 200, "{}", reply.body);
    }
    let path = format!("{}/board", desk.campaign);
    let started = Instant::now();
    let (_, event) = desk.editor.follow(&path).await.next().await.unwrap();
    let seconds = started.elapsed().as_secs_f64();
    let cards = event["board"]["nodes"].as_object().unwrap().len();
    println!("{seconds:.4} s for {cards} cards");
}
