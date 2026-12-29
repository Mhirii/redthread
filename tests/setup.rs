//! An AI agent takes a test from its files to its results, only with tools and the script that
//! uploads a file.

use std::fs::{self, File};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::Duration;

use jiff::tz::Offset;
use redthread_core::Role;
use redthread_testgen::{Scenario, Time, Variant, generate, results, write_big};
use redthread_tests::desk::Desk;
use redthread_tests::{Client, PUBLIC_URL, TestServer};
use serde_json::{Value, json};
use sqlx::postgres::{PgConnectOptions, PgPoolOptions};
use uuid::Uuid;

/// The computer of an agent: its files, and a `curl` that notes what it is called with.
pub(crate) struct Laptop {
    folder: PathBuf,
    token: String,
    server: String,
}

impl Drop for Laptop {
    fn drop(&mut self) {
        drop(fs::remove_dir_all(&self.folder));
    }
}

impl Laptop {
    pub(crate) fn new(server: &TestServer, token: &str) -> Self {
        let folder = std::env::temp_dir().join(format!("redthread-setup-{}", Uuid::new_v4()));
        fs::create_dir_all(folder.join("bin")).unwrap();
        let curl = folder.join("bin/curl");
        let noting = "#!/bin/sh\nprintf '%s\\n' \"$*\" >> \"$NOTES\"\n\
                      PATH=${PATH#*:} exec curl \"$@\"\n";
        fs::write(&curl, noting).unwrap();
        let made = Command::new("chmod").arg("+x").arg(&curl).status();
        assert!(made.unwrap().success());
        Self {
            folder,
            token: token.to_owned(),
            server: format!("http://{}", server.address),
        }
    }

    pub(crate) fn write(&self, name: &str, data: &[u8]) -> PathBuf {
        let path = self.folder.join(name);
        fs::write(&path, data).unwrap();
        path
    }

    pub(crate) fn start(&self, answer: &Value) -> Child {
        let text = answer["script"].as_str().unwrap();
        assert!(text.contains(PUBLIC_URL) && !text.contains(&self.token));
        // The servers under test aren't at the address they believe they have.
        let script = self.write("send.sh", text.replace(PUBLIC_URL, &self.server).as_bytes());
        let said = |name| {
            let mut how = File::options();
            how.create(true).append(true);
            how.open(self.folder.join(name)).unwrap()
        };
        let path = std::env::var("PATH").unwrap();
        Command::new("sh")
            .arg(script)
            .env(
                "PATH",
                format!("{}:{path}", self.folder.join("bin").display()),
            )
            .env("NOTES", self.folder.join("notes"))
            .env("REDTHREAD_TOKEN", &self.token)
            .stdin(Stdio::null())
            .stdout(said("said"))
            .stderr(said("said"))
            .spawn()
            .unwrap()
    }

    /// Waits without stopping the server, which runs in the same thread.
    pub(crate) async fn finish(&self, mut script: Child) {
        let status = loop {
            if let Some(status) = script.try_wait().unwrap() {
                break status;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        };
        assert!(status.success(), "{}", self.read("said"));
    }

    pub(crate) async fn upload(&self, agent: &mut Client, run: &Value, path: &Path) -> Value {
        let answer = agent.tool("upload_file", asking(run, path)).await.unwrap();
        self.finish(self.start(&answer)).await;
        answer["file"].clone()
    }

    fn read(&self, name: &str) -> String {
        fs::read_to_string(self.folder.join(name)).unwrap_or_default()
    }

    /// The numbers of the parts that `curl` was asked to send.
    fn parts(&self) -> Vec<usize> {
        let notes = self.read("notes");
        let sent = notes.lines().filter_map(|line| line.split_once("/parts/"));
        sent.map(|(_, number)| number.parse().unwrap()).collect()
    }
}

fn asking(run: &Value, path: &Path) -> Value {
    let size = fs::metadata(path).unwrap().len();
    json!({ "run": run, "path": path.to_str().unwrap(), "size": size })
}

fn last(path: &str) -> Value {
    json!(path.rsplit('/').next().unwrap())
}

#[sqlx::test(migrations = false)]
async fn a_big_file_goes_on_where_it_stopped(_: PgPoolOptions, database: PgConnectOptions) {
    let mut desk = Desk::new(&database).await;
    let (_, token) = desk.editor.create_token("Laptop", false).await;
    let mut agent = Client::agent(desk.server.address, &token);
    let laptop = Laptop::new(&desk.server, &token);
    let path = laptop.folder.join(r#"it's a "big" $(run) ;.jtl"#);
    write_big(1, 200 * 1024 * 1024, &mut File::create(&path).unwrap()).unwrap();

    let run = last(&desk.run);
    let answer = agent.tool("upload_file", asking(&run, &path)).await;
    let answer = answer.unwrap();
    let parts = answer["parts"].as_u64().unwrap() as usize;
    assert_eq!(parts, 26);
    let left = async |desk: &mut Desk| -> Vec<usize> {
        let missing = desk.files().await[0]["missing"].clone();
        serde_json::from_value(missing).unwrap()
    };

    let mut first = laptop.start(&answer);
    while left(&mut desk).await.len() > parts / 2 {
        assert!(
            first.try_wait().unwrap().is_none(),
            "{}",
            laptop.read("said")
        );
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
    first.kill().unwrap();
    first.wait().unwrap();
    // The part on its way still arrives.
    let missing = loop {
        tokio::time::sleep(Duration::from_millis(500)).await;
        let missing = left(&mut desk).await;
        if missing.len() + laptop.parts().len() == parts {
            break missing;
        }
    };
    assert!(!missing.is_empty() && missing.len() <= parts / 2);
    let status = agent.tool("get_job_status", json!({ "run": run })).await;
    let status = status.unwrap();
    assert_eq!(status["files"][0]["parts_missing"], missing.len());
    assert_eq!(status["done"], false);

    let before = laptop.parts().len();
    laptop.finish(laptop.start(&answer)).await;
    assert_eq!(laptop.parts()[before..], missing);
    // A third start finds nothing to do.
    laptop.finish(laptop.start(&answer)).await;
    assert_eq!(laptop.parts().len(), parts);
    assert_eq!(desk.files().await[0]["state"], "waiting");
    for shown in ["said", "notes"] {
        assert!(!laptop.read(shown).contains(&token), "{shown}");
    }

    let service = &desk.server.service;
    let context = service.authenticate_token(&token).await.unwrap();
    let id = answer["file"].as_str().unwrap().parse().unwrap();
    let mut stored = service.download(&context, id).await.unwrap();
    let mut sent = File::open(&path).unwrap();
    while let Some(piece) = stored.next().await.unwrap() {
        let mut same = vec![0; piece.len()];
        sent.read_exact(&mut same).unwrap();
        assert!(piece == same, "the file changed on the way");
    }
    assert_eq!(sent.read(&mut [0]).unwrap(), 0);
}

#[sqlx::test(migrations = false)]
async fn an_agent_goes_from_nothing_to_incidents(_: PgPoolOptions, database: PgConnectOptions) {
    let server = TestServer::start(&database).await;
    let mut ada = server.person("ada").await;
    let (_, token) = ada.create_token("Laptop", false).await;
    let mut agent = Client::agent(server.address, &token);
    let laptop = Laptop::new(&server, &token);
    let mut done = async |tool: &str, arguments: Value| {
        let answer = agent.tool(tool, arguments).await;
        answer.unwrap_or_else(|why| panic!("{tool}: {why}"))
    };

    let none = done("list_projects", json!({})).await;
    assert_eq!(none["projects"], json!([]));
    let project = done("create_project", json!({ "name": "Webshop" })).await;
    let new = json!({ "project": project["project"], "name": "Q3" });
    let campaign = done("create_campaign", new).await["campaign"].clone();
    let new = json!({ "campaign": campaign, "kind": "load" });
    let run = done("create_run", new).await["run"].clone();

    let data = generate(Scenario::LoginCascade, 1).unwrap();
    let days = Variant {
        time: Time::Text {
            format: "%d/%m/%Y %H:%M:%S.%3f",
            offset: Offset::UTC,
        },
        ..Variant::default()
    };
    let days = results(Scenario::LoginCascade, 1, &days).unwrap();
    let mut agent = Client::agent(server.address, &token);
    let jtl = laptop.write("results.jtl", &days);
    let jtl = laptop.upload(&mut agent, &run, &jtl).await;
    let jmx = laptop.write("script.jmx", &data.script);
    laptop.upload(&mut agent, &run, &jmx).await;
    let ours = json!({ "run": run });
    let status = done("get_job_status", ours.clone()).await;
    assert_eq!(status["working"], true);
    server.work().await;

    // It says which file asks for what.
    let status = done("get_job_status", ours.clone()).await;
    assert_eq!(
        (&status["done"], &status["working"]),
        (&json!(false), &json!(false))
    );
    let missing = status["missing"][0].as_str().unwrap();
    assert!(missing.contains(jtl.as_str().unwrap()), "{missing}");
    assert!(missing.contains("date_order"), "{missing}");
    let settings = json!({ "file": jtl, "date_order": "day_first", "timezone": "UTC" });
    let file = done("set_file_settings", settings).await;
    assert_eq!(file["state"], "waiting");
    // What was left out of the call stays.
    let settings = json!({ "file": jtl, "row_time": "start" });
    let file = done("set_file_settings", settings).await;
    assert_eq!(file["settings"]["date_order"], "day_first");
    assert_eq!(file["settings"]["timezone"], "UTC");
    server.work().await;

    // Only the limits are missing now.
    let why = agent.tool("get_job_status", ours.clone()).await;
    assert!(why.unwrap_err().contains("set_sla"));
    let limits = json!({
        "campaign": campaign,
        "default": { "avg_ms": 1000, "p90_ms": 2000, "error_rate": 0.01 },
    });
    let set = done("set_sla", limits).await;
    assert_eq!(set["replaced"], Value::Null);
    assert_eq!(set["limits"]["confirmed"], true);
    assert_eq!(done("get_job_status", ours.clone()).await["working"], true);
    server.work().await;
    let status = done("get_job_status", ours.clone()).await;
    assert_eq!(status["done"], true, "{status}");
    let found = done("list_incidents", ours).await;
    assert!(
        !found["incidents"].as_array().unwrap().is_empty(),
        "{found}"
    );
}

#[sqlx::test(migrations = false)]
async fn set_sla_says_what_it_replaced(_: PgPoolOptions, database: PgConnectOptions) {
    let mut desk = Desk::new(&database).await;
    let (_, token) = desk.editor.create_token("Laptop", false).await;
    let mut agent = Client::agent(desk.server.address, &token);
    let by_hand = json!({
        "default": { "average": 700, "percentiles": { "95": 900 }, "error_rate": 20_000 },
        "overrides": { "Pay \"now\"": { "average": 50, "percentiles": {}, "error_rate": null } },
    });
    let path = format!("{}/sla", desk.campaign);
    let reply = desk.editor.send("PUT", &path, Some(by_hand)).await;
    assert_eq!(reply.status, 200, "{}", reply.body);

    let campaign = last(&desk.campaign);
    for (wrong, why) in [
        (json!({}), "no limit"),
        (json!({ "default": { "p95": 1 } }), "p95"),
        (json!({ "default": { "avg_ms": "1s" } }), "milliseconds"),
        (json!({ "default": { "error_rate": 5 } }), "share"),
        (json!({ "default": 5 }), "default"),
    ] {
        let mut wrong = wrong;
        wrong["campaign"] = campaign.clone();
        let refused = agent.tool("set_sla", wrong).await.unwrap_err();
        assert!(refused.contains(why), "{refused}");
    }

    let old = json!({
        "default": { "avg_ms": 700, "p95_ms": 900, "error_rate": 0.02 },
        "overrides": { "Pay \"now\"": { "avg_ms": 50 } },
        "confirmed": true, "copied_from": null,
    });
    let new = json!({ "campaign": campaign, "default": { "avg_ms": 800 } });
    let set = agent.tool("set_sla", new).await.unwrap();
    assert_eq!(set["replaced"], old);
    assert_eq!(set["limits"]["default"], json!({ "avg_ms": 800 }));
    assert_eq!(set["limits"]["overrides"], json!({}));
    // What it gives back can be sent again.
    let back = json!({
        "campaign": campaign, "default": old["default"], "overrides": old["overrides"],
    });
    let set = agent.tool("set_sla", back).await.unwrap();
    assert_eq!(set["limits"], old);
    let app = desk.editor.get(&desk.campaign).await.json();
    assert_eq!(app["sla"]["confirmed"], true);
}

/// The role is that of the person, and the service decides.
#[sqlx::test(migrations = false)]
async fn a_token_sets_up_what_its_person_may(_: PgPoolOptions, database: PgConnectOptions) {
    let mut desk = Desk::new(&database).await;
    let mut stranger = desk.server.person("stranger").await;
    let (_, token) = stranger.create_token("Elsewhere", false).await;
    let mut agent = Client::agent(desk.server.address, &token);
    let file = desk.announce("results.jtl", 4).await["id"].clone();
    let (campaign, run) = (last(&desk.campaign), last(&desk.run));
    let project = desk.editor.get(&desk.campaign).await.json()["project"].clone();
    for (tool, arguments) in [
        (
            "create_campaign",
            json!({ "project": project, "name": "Mine" }),
        ),
        ("create_run", json!({ "campaign": campaign })),
        (
            "set_sla",
            json!({ "campaign": campaign, "default": { "avg_ms": 1 } }),
        ),
        (
            "upload_file",
            json!({ "run": run, "path": "/a.jtl", "size": 4 }),
        ),
        (
            "set_file_settings",
            json!({ "file": file, "left_out": true }),
        ),
        ("get_job_status", json!({ "run": run })),
    ] {
        let refused = agent.tool(tool, arguments).await.unwrap_err();
        assert!(
            refused.starts_with("Nothing here has this ID"),
            "{tool}: {refused}"
        );
    }
    let id = file.as_str().unwrap();
    for (method, path) in [("PUT", "parts/1"), ("POST", "complete")] {
        let path = format!("/api/files/{id}/{path}");
        let reply = agent.send_bytes(method, &path, b"four").await;
        assert_eq!((reply.status, reply.error()), (404, "not_found".to_owned()));
    }

    // With two workspaces, it has to say which.
    let operator = &desk.server.operator;
    let given = operator.set_role("stranger@example.com", "editor's workspace", Role::Edit);
    given.await.unwrap();
    let new = json!({ "name": "Webshop" });
    let refused = agent.tool("create_project", new.clone()).await.unwrap_err();
    assert!(refused.contains("editor's workspace"), "{refused}");
    assert!(refused.contains("stranger's workspace"), "{refused}");
    let all = stranger.get("/api/workspaces").await.json();
    let new = json!({ "name": "Webshop", "workspace": all[0]["id"] });
    agent.tool("create_project", new.clone()).await.unwrap();
    let taken = agent.tool("create_project", new).await.unwrap_err();
    assert!(taken.contains("this name already"), "{taken}");
}
