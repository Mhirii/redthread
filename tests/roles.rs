//! What each role may do in a workspace.

use redthread_core::Role;
use redthread_service::ServiceError;
use redthread_tests::desk::{Desk, path_of, send};
use redthread_tests::{Client, PASSWORD, TestServer};
use serde_json::{Value, json};
use sqlx::postgres::{PgConnectOptions, PgPoolOptions};
use uuid::Uuid;

#[sqlx::test(migrations = false)]
async fn each_role_allows_what_it_should_and_nothing_more(
    _: PgPoolOptions,
    database: PgConnectOptions,
) {
    let server = TestServer::start(&database).await;
    let workspace = server.add_person("owner").await;
    let email = "ada@example.com";
    server.operator.add_user(email, PASSWORD).await.unwrap();
    let mut client = server.client();
    client.log_in(email, PASSWORD).await;
    let context = server
        .service
        .authenticate(&client.cookies["redthread_access"])
        .unwrap();
    let path = format!("/api/workspaces/{workspace}");

    for needed in [Role::View, Role::Edit, Role::Admin] {
        let refused = server.service.require_role(&context, workspace, needed);
        assert!(matches!(refused.await, Err(ServiceError::NotFound)));
    }
    assert_eq!(client.get(&path).await.status, 404);

    // The same login throughout: a role counts from the next request on, up or down.
    for (role, allowed) in [
        (Role::Admin, [true, true, true]),
        (Role::Edit, [true, true, false]),
        (Role::View, [true, false, false]),
    ] {
        server
            .operator
            .set_role(email, "owner's workspace", role)
            .await
            .unwrap();
        for (needed, allowed) in [Role::View, Role::Edit, Role::Admin]
            .into_iter()
            .zip(allowed)
        {
            let result = server
                .service
                .require_role(&context, workspace, needed)
                .await;
            match result {
                Ok(found) => assert!(allowed && found.role == role, "{role:?} got {needed:?}"),
                Err(ServiceError::Forbidden) => assert!(!allowed, "{role:?} lacks {needed:?}"),
                Err(other) => panic!("{other}"),
            }
        }
        let reply = client.get(&path).await;
        assert_eq!(reply.status, 200);
        assert_eq!(reply.json()["role"], role.as_str());
        let list = client.get("/api/workspaces").await.json();
        assert_eq!(list.as_array().unwrap().len(), 1);
        assert_eq!(list[0]["name"], "owner's workspace");
    }
}

/// What the search gives someone: the titles of the cards and the names of the files.
async fn found(client: &mut Client, project: &str, words: &str) -> [Vec<String>; 2] {
    let path = format!("{project}/search");
    let body = json!({ "words": words });
    let reply = client.send("POST", &path, Some(body)).await;
    assert_eq!(reply.status, 200, "{}", reply.body);
    let reply = reply.json();
    [("cards", "title"), ("files", "name")].map(|(list, name)| {
        let all = reply[list].as_array().unwrap().iter();
        all.map(|one| one[name].as_str().unwrap().to_owned())
            .collect()
    })
}

fn card(id: &str, problem: &str, level: &str, title: &str, body: &str, kind: &Value) -> Value {
    json!({
        "type": "add_node", "id": id, "home": { "problem": problem, "place": null },
        "level": level,
        "content": { "title": title, "body": body, "by_person": [], "kind": kind },
    })
}

#[sqlx::test(migrations = false)]
async fn a_search_finds_only_what_someone_sees(_: PgPoolOptions, database: PgConnectOptions) {
    let mut desk = Desk::new(&database).await;
    let project = desk.project().await;
    let run = desk.run.rsplit('/').next().unwrap().to_owned();
    let metrics = "time,cpu_usage,hikari_pool_active\n2026-03-02T09:00:00Z,20,4\n\
                   2026-03-02T09:01:00Z,30,50\n";
    desk.upload("db-metrics.csv", metrics.as_bytes()).await;
    let log = "2026-03-02 14:00:02,000 INFO o.a.j.e.StandardJMeterEngine: Running the test!\n\
               2026-03-02 14:31:07,412 ERROR o.a.j.t.JMeterThread: Out of memory error\n";
    desk.upload("jmeter.log", log.as_bytes()).await;
    let picture = b"\x89PNG\r\n\x1a\nmade up";
    let file = path_of(&desk.announce("grafana-heap.png", picture.len()).await);
    send(&mut desk.editor, &file, 1, picture).await;
    let reply = desk.editor.post(&format!("{file}/complete")).await;
    assert_eq!(reply.status, 200, "{}", reply.body);
    desk.server.work().await;

    let [home, public, own, shot, batch] = [(); 5].map(|()| Uuid::new_v4().to_string());
    let idea = json!({
        "type": "hypothesis", "runs": [run], "status": { "type": "open" }, "would_settle": "",
        "left_out": null,
    });
    let shown = json!({
        "type": "evidence", "run": run, "time": null, "strokes": [], "body_by": { "type": "open" },
        "content": { "type": "file", "file": file.rsplit('/').next().unwrap() },
    });
    let node = json!({ "type": "node", "id": public });
    let mut evidence = card(&shot, &home, "private", "Dashboard", "", &shown);
    evidence["home"] = Value::Null;
    let person = json!({ "type": "person" });
    let ops = json!([
        { "type": "add_problem", "id": home, "name": "Slow checkout", "place": null },
        card(&public, &home, "internal", "Connections run out", "HikariPool took 15032 ms.", &idea),
        card(&own, &home, "private", "My giraffe", "Is it the pool?", &idea),
        evidence,
        { "type": "add_link", "id": Uuid::new_v4(), "from": shot, "to": own, "level": "private",
          "content": { "kind": "supports", "rationale": "", "rationale_by": person,
                       "side_by": person } },
        { "type": "set_hypothesis", "id": public, "verdict": { "type": "confirmed" } },
        { "type": "verify", "item": node },
        { "type": "publish", "item": node },
        // Nobody checked it since.
        { "type": "edit_node", "id": public, "title": null, "body": "HikariPool and the zebra." },
    ]);
    let path = format!("{}/board/changes", desk.campaign);
    let body = json!({ "batch": batch, "ops": ops });
    let reply = desk.editor.send("POST", &path, Some(body)).await;
    assert_eq!(reply.status, 200, "{}", reply.body);

    let mut colleague = desk.member("colleague", Role::Edit).await;
    let mut viewer = desk.member("viewer", Role::View).await;
    let nothing = || (vec![], vec![]);
    let public = "Connections run out";
    for (words, editor, other, client) in [
        // The private card is only for its owner.
        (
            "pool",
            (vec![public, "My giraffe"], vec!["db-metrics.csv"]),
            (vec![public], vec!["db-metrics.csv"]),
            (vec![public], vec![]),
        ),
        (
            "giraffe",
            (vec!["My giraffe"], vec![]),
            nothing(),
            nothing(),
        ),
        // A picture is found through its card and in no other way.
        (
            "grafana heap",
            (vec!["Dashboard"], vec![]),
            nothing(),
            nothing(),
        ),
        (
            "zebra",
            (vec![public], vec![]),
            (vec![public], vec![]),
            nothing(),
        ),
        ("15032", nothing(), nothing(), (vec![public], vec![])),
        ("503", nothing(), nothing(), nothing()),
        // One word in the name, the other in what it holds.
        (
            "metrics hikari",
            (vec![], vec!["db-metrics.csv"]),
            (vec![], vec!["db-metrics.csv"]),
            nothing(),
        ),
        ("metrics giraffe", nothing(), nothing(), nothing()),
        (
            "erreur mémoire",
            (vec![], vec!["jmeter.log"]),
            (vec![], vec!["jmeter.log"]),
            nothing(),
        ),
        ("  ", nothing(), nothing(), nothing()),
    ] {
        for (who, wanted) in [
            (&mut desk.editor, editor),
            (&mut colleague, other),
            (&mut viewer, client),
        ] {
            let [mut cards, files] = found(who, &project, words).await;
            // All of them are from the same moment.
            cards.sort();
            assert_eq!(
                (cards, files),
                (texts(&wanted.0), texts(&wanted.1)),
                "{words}"
            );
        }
    }

    let mut stranger = desk.server.person("stranger").await;
    let body = json!({ "words": "pool" });
    let path = format!("{project}/search");
    assert_eq!(stranger.send("POST", &path, Some(body)).await.status, 404);
}

fn texts(all: &[&str]) -> Vec<String> {
    all.iter().map(ToString::to_string).collect()
}

#[sqlx::test(migrations = false)]
async fn the_list_to_fetch_keeps_private_cards_to_their_owner(
    _: PgPoolOptions,
    database: PgConnectOptions,
) {
    let mut desk = Desk::new(&database).await;
    let run = desk.run.rsplit('/').next().unwrap().to_owned();
    let [home, shared, own, batch] = [(); 4].map(|()| Uuid::new_v4().to_string());
    let idea = |wanted: &str| {
        json!({
            "type": "hypothesis", "runs": [run], "status": { "type": "open" },
            "would_settle": wanted, "left_out": null,
        })
    };
    let ops = json!([
        { "type": "add_problem", "id": home, "name": "Slow checkout", "place": null },
        card(&shared, &home, "internal", "Pool", "", &idea("The thread dump")),
        card(&own, &home, "private", "Giraffe", "", &idea("The giraffe log")),
    ]);
    let path = format!("{}/board/changes", desk.campaign);
    let body = json!({ "batch": batch, "ops": ops });
    let reply = desk.editor.send("POST", &path, Some(body)).await;
    assert_eq!(reply.status, 200, "{}", reply.body);

    let mut colleague = desk.member("colleague", Role::Edit).await;
    let mut viewer = desk.member("viewer", Role::View).await;
    let path = format!("{}/to-fetch", desk.campaign);
    let reply = desk.editor.get(&path).await;
    assert_eq!(reply.status, 200, "{}", reply.body);
    let mine = reply.json();
    assert!(mine["rows"].to_string().contains("The giraffe log"));
    for list in [&mine["for_others"], &colleague.get(&path).await.json()] {
        assert!(list.to_string().contains("The thread dump"), "{list}");
        assert!(
            !list.to_string().to_lowercase().contains("giraffe"),
            "{list}"
        );
    }
    let refused = viewer.get(&path).await;
    assert!(matches!(refused.status, 403 | 404), "{}", refused.status);
}
