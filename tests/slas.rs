//! The limits of a campaign: where they come from, who can change them, and reading them from YAML.

use redthread_core::Role;
use redthread_tests::{Client, PASSWORD, TestServer};
use serde_json::{Value, json};
use sqlx::postgres::{PgConnectOptions, PgPoolOptions};

/// A project of a new person, and the path of its campaigns.
async fn project(server: &TestServer) -> (Client, String) {
    let workspace = server.add_person("owner").await;
    let mut owner = server.client();
    owner.log_in("owner@example.com", PASSWORD).await;
    let path = format!("/api/workspaces/{workspace}/projects");
    let reply = owner.send("POST", &path, Some(json!({ "name": "Checkout" })));
    let project = reply.await.json()["id"].as_str().unwrap().to_owned();
    (owner, format!("/api/projects/{project}/campaigns"))
}

/// Creates a campaign, and returns its path and its limits.
async fn campaign(client: &mut Client, campaigns: &str, name: &str) -> (String, Value) {
    let reply = client.send("POST", campaigns, Some(json!({ "name": name })));
    let reply = reply.await;
    assert_eq!(reply.status, 201);
    let created = reply.json();
    let path = format!("/api/campaigns/{}", created["id"].as_str().unwrap());
    (path, created["sla"].clone())
}

fn average(millis: u64) -> Value {
    json!({
        "default": { "average": millis, "percentiles": {}, "error_rate": null },
        "overrides": {}
    })
}

#[sqlx::test(migrations = false)]
async fn a_new_campaign_starts_with_the_limits_of_the_last_one(
    _: PgPoolOptions,
    database: PgConnectOptions,
) {
    let server = TestServer::start(&database).await;
    let (mut owner, campaigns) = project(&server).await;

    let (spring, none) = campaign(&mut owner, &campaigns, "Spring").await;
    assert_eq!(none, Value::Null);
    let spring = format!("{spring}/sla");
    let reply = owner.send("PUT", &spring, Some(average(500)));
    let saved = json!({ "rules": average(500), "confirmed": true, "from": null });
    assert_eq!(reply.await.json()["sla"], saved);

    // Copied, and not counted until a person says so.
    let copy = json!({ "rules": average(500), "confirmed": false, "from": "Spring" });
    let (summer, copied) = campaign(&mut owner, &campaigns, "Summer").await;
    assert_eq!(copied, copy);
    assert_eq!(owner.get(&summer).await.json()["sla"], copy);

    // The newest one has only a copy, so the older one is still the last with limits.
    let (_, copied) = campaign(&mut owner, &campaigns, "Autumn").await;
    assert_eq!(copied, copy);

    let path = format!("{summer}/sla");
    let reply = owner.send("PUT", &path, Some(average(700)));
    let saved = json!({ "rules": average(700), "confirmed": true, "from": null });
    assert_eq!(reply.await.json()["sla"], saved);
    assert_eq!(owner.get(&summer).await.json()["sla"], saved);
    let (_, copied) = campaign(&mut owner, &campaigns, "Winter").await;
    let copy = json!({ "rules": average(700), "confirmed": false, "from": "Summer" });
    assert_eq!(copied, copy);

    // Another project has nothing to do with it.
    let workspaces = owner.get("/api/workspaces").await.json();
    let workspace = workspaces[0]["id"].as_str().unwrap();
    let path = format!("/api/workspaces/{workspace}/projects");
    let reply = owner.send("POST", &path, Some(json!({ "name": "Search" })));
    let other = reply.await.json()["id"].as_str().unwrap().to_owned();
    let other = format!("/api/projects/{other}/campaigns");
    assert_eq!(campaign(&mut owner, &other, "Spring").await.1, Value::Null);
}

#[sqlx::test(migrations = false)]
async fn an_editor_changes_limits_and_a_viewer_does_not(
    _: PgPoolOptions,
    database: PgConnectOptions,
) {
    let server = TestServer::start(&database).await;
    let (mut owner, campaigns) = project(&server).await;
    let (path, _) = campaign(&mut owner, &campaigns, "Spring").await;
    let (sla, read) = (format!("{path}/sla"), format!("{path}/sla/read"));
    let mut people = Vec::new();
    for (name, role) in [("editor", Role::Edit), ("viewer", Role::View)] {
        let email = format!("{name}@example.com");
        server.operator.add_user(&email, PASSWORD).await.unwrap();
        let given = server.operator.set_role(&email, "owner's workspace", role);
        given.await.unwrap();
        let mut client = server.client();
        client.log_in(&email, PASSWORD).await;
        people.push(client);
    }
    let [editor, viewer] = &mut people[..] else {
        panic!("two people");
    };

    let reply = editor.send("PUT", &sla, Some(average(500))).await;
    assert_eq!(reply.status, 200);
    let yaml = json!({ "text": "default: { avg_ms: 5 }" });
    for (method, path, body) in [("PUT", &sla, average(900)), ("POST", &read, yaml)] {
        let reply = viewer.send(method, path, Some(body)).await;
        assert_eq!((reply.status, reply.error()), (403, "forbidden".to_owned()));
    }
    // Until publishing exists, a viewer sees names only.
    assert_eq!(viewer.get(&path).await.json()["sla"], Value::Null);
    assert_eq!(viewer.get(&campaigns).await.json()[0]["sla"], Value::Null);
    let kept = editor.get(&path).await.json();
    assert_eq!(kept["sla"]["rules"], average(500));

    // One limit is enough, and none is not.
    let one_action = json!({
        "default": { "average": null, "percentiles": {}, "error_rate": null },
        "overrides": { "Pay": { "average": null, "percentiles": { "95": 800 }, "error_rate": null } }
    });
    let reply = editor.send("PUT", &sla, Some(one_action.clone())).await;
    assert_eq!(reply.json()["sla"]["rules"], one_action);
    let mut nothing = one_action.clone();
    nothing["overrides"] = json!({});
    let mut no_percentile = one_action.clone();
    no_percentile["overrides"]["Pay"]["percentiles"] = json!({ "101": 800 });
    let mut too_many_errors = one_action.clone();
    too_many_errors["default"]["error_rate"] = json!(1_000_001);
    let mut no_name = one_action.clone();
    no_name["overrides"] = json!({ " ": average(5)["default"] });
    for wrong in [nothing, no_percentile, too_many_errors, no_name] {
        let reply = editor.send("PUT", &sla, Some(wrong)).await;
        assert_eq!(
            (reply.status, reply.error()),
            (400, "bad_request".to_owned())
        );
    }
    assert_eq!(editor.get(&path).await.json()["sla"]["rules"], one_action);
}

/// The first YAML block after "SLA rules" in `docs/pipeline.md`.
fn example() -> String {
    let root = std::env::var("CARGO_MANIFEST_DIR").unwrap();
    let page = std::fs::read_to_string(format!("{root}/../docs/pipeline.md")).unwrap();
    let rules = page.split_once("**SLA rules").unwrap().1;
    let yaml = rules.split_once("```yaml\n").unwrap().1;
    yaml.split_once("```").unwrap().0.to_owned()
}

#[sqlx::test(migrations = false)]
async fn a_yaml_file_is_read_and_not_saved(_: PgPoolOptions, database: PgConnectOptions) {
    let server = TestServer::start(&database).await;
    let (mut owner, campaigns) = project(&server).await;
    let (path, _) = campaign(&mut owner, &campaigns, "Spring").await;
    let read = format!("{path}/sla/read");

    let reply = owner.send("POST", &read, Some(json!({ "text": example() })));
    let reply = reply.await;
    assert_eq!(reply.status, 200);
    let found = reply.json();
    assert_eq!(found["code"], "read");
    assert_eq!(
        found["rules"]["default"],
        json!({ "average": 1000, "percentiles": { "90": 2000 }, "error_rate": 10_000 })
    );
    assert_eq!(
        found["rules"]["overrides"],
        json!({
            "Checkout": {
                "average": null, "percentiles": { "90": 3000, "95": 4000 }, "error_rate": null
            }
        })
    );

    for (text, answer) in [
        (
            "default:\n  avg_ms: 5\n  max_ms: 9\n",
            json!({ "code": "unknown_limit", "line": 3, "name": "max_ms" }),
        ),
        (
            "default:\n  avg_ms: soon\n",
            json!({ "code": "not_a_time", "line": 2, "name": "avg_ms" }),
        ),
        (
            "overrides:\n  Pay:\n    error_rate: 5\n",
            json!({ "code": "not_a_share", "line": 3 }),
        ),
        (
            "default:\n  avg_ms: 5\nlimits:\n",
            json!({ "code": "not_understood", "line": 3 }),
        ),
        ("", json!({ "code": "no_limit" })),
    ] {
        let reply = owner.send("POST", &read, Some(json!({ "text": text })));
        let reply = reply.await;
        assert_eq!((reply.status, reply.json()), (200, answer), "{text}");
    }
    assert_eq!(owner.get(&path).await.json()["sla"], Value::Null);
}
