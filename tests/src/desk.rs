//! The usual start of a test about files.

use redthread_core::{PART_SIZE, Role};
use serde_json::{Value, json};
use sqlx::postgres::PgConnectOptions;
use uuid::Uuid;

use crate::{Client, PASSWORD, TestServer};

/// Nothing set about how to read a file.
pub fn as_it_comes() -> Value {
    json!({ "timezone": null, "date_order": null, "row_time": "start", "accept_broken": false })
}

pub fn part(data: &[u8], number: usize) -> &[u8] {
    data.chunks(PART_SIZE.try_into().unwrap())
        .nth(number - 1)
        .unwrap()
}

/// Someone with edit, a run of theirs, and what they do with it.
pub struct Desk {
    pub server: TestServer,
    pub editor: Client,
    /// The campaign the run is in, as a path.
    pub campaign: String,
    pub run: String,
}

impl Desk {
    pub async fn new(database: &PgConnectOptions) -> Self {
        let server = TestServer::start(database).await;
        let workspace = server.add_person("editor").await;
        let mut editor = server.client();
        editor.log_in("editor@example.com", PASSWORD).await;
        let mut create = async |path: String, body: Value| {
            let reply = editor.send("POST", &path, Some(body)).await;
            assert_eq!(reply.status, 201, "{}", reply.body);
            reply.json()["id"].as_str().unwrap().to_owned()
        };
        let name = json!({ "name": "Checkout" });
        let path = format!("/api/workspaces/{workspace}/projects");
        let project = create(path, name.clone()).await;
        let campaign = create(format!("/api/projects/{project}/campaigns"), name).await;
        let body = json!({ "name": null, "kind": null });
        let run = create(format!("/api/campaigns/{campaign}/runs"), body).await;
        Self {
            server,
            editor,
            campaign: format!("/api/campaigns/{campaign}"),
            run: format!("/api/runs/{run}"),
        }
    }

    /// The project the run is in, as a path.
    pub async fn project(&mut self) -> String {
        let campaign = self.editor.get(&self.campaign).await.json();
        format!("/api/projects/{}", campaign["project"].as_str().unwrap())
    }

    /// Someone else with this role on the editor's workspace, logged in.
    pub async fn member(&self, name: &str, role: Role) -> Client {
        let email = format!("{name}@example.com");
        let operator = &self.server.operator;
        operator.add_user(&email, PASSWORD).await.unwrap();
        let done = operator.set_role(&email, "editor's workspace", role);
        done.await.unwrap();
        let mut client = self.server.client();
        assert_eq!(client.log_in(&email, PASSWORD).await.status, 204);
        client
    }

    /// Goes on with a new project in the same workspace, with a campaign and a run.
    pub async fn next_project(&mut self, name: &str) {
        let workspaces = self.editor.get("/api/workspaces").await.json();
        let workspace = workspaces[0]["id"].as_str().unwrap();
        let mut path = format!("/api/workspaces/{workspace}/projects");
        for next in ["/api/projects/{}/campaigns", "/api/campaigns/{}"] {
            let body = json!({ "name": name });
            let reply = self.editor.send("POST", &path, Some(body)).await;
            assert_eq!(reply.status, 201, "{}", reply.body);
            path = next.replace("{}", reply.json()["id"].as_str().unwrap());
        }
        self.campaign = path;
        self.next_run().await;
    }

    /// Puts a problem with one card on the board, and returns the card.
    pub async fn add_card(&mut self, title: &str, level: &str) -> String {
        let [problem, card, batch] = [(); 3].map(|()| Uuid::new_v4().to_string());
        let content = json!({
            "title": title, "body": "", "kind": { "type": "note" }, "by_person": []
        });
        let ops = json!([
            { "type": "add_problem", "id": problem, "name": title, "place": null },
            { "type": "add_node", "id": card, "home": { "problem": problem, "place": null },
              "level": level, "content": content },
        ]);
        let body = json!({ "batch": batch, "ops": ops });
        let path = format!("{}/board/changes", self.campaign);
        let reply = self.editor.send("POST", &path, Some(body)).await;
        assert_eq!(reply.status, 200, "{}", reply.body);
        card
    }

    pub async fn announce(&mut self, name: &str, size: usize) -> Value {
        let body =
            json!({ "name": name, "size": size, "injector": null, "settings": as_it_comes() });
        let path = format!("{}/files", self.run);
        let reply = self.editor.send("POST", &path, Some(body)).await;
        assert_eq!(reply.status, 201, "{}", reply.body);
        reply.json()
    }

    /// Announces a file and sends all of it.
    pub async fn upload(&mut self, name: &str, data: &[u8]) -> String {
        let file = path_of(&self.announce(name, data.len()).await);
        for number in 1..=data.len().div_ceil(PART_SIZE.try_into().unwrap()) {
            send(&mut self.editor, &file, number, part(data, number)).await;
        }
        let reply = self.editor.post(&format!("{file}/complete")).await;
        assert_eq!(reply.status, 200, "{}", reply.body);
        assert_eq!(reply.json()["state"], "waiting");
        file
    }

    /// Goes on with a new run of the same campaign.
    pub async fn next_run(&mut self) {
        let body = json!({ "name": null, "kind": null });
        let path = format!("{}/runs", self.campaign);
        let reply = self.editor.send("POST", &path, Some(body)).await;
        assert_eq!(reply.status, 201, "{}", reply.body);
        self.run = format!("/api/runs/{}", reply.json()["id"].as_str().unwrap());
    }

    /// One file of the run, as the front end gets it.
    pub async fn file(&mut self, path: &str) -> Value {
        let files = self.files().await;
        let found = files
            .as_array()
            .unwrap()
            .iter()
            .find(|f| path_of(f) == path);
        found.unwrap().clone()
    }

    pub async fn set(&mut self, file: &str, settings: Value, left_out: bool) -> Value {
        let body = json!({ "settings": settings, "left_out": left_out, "main_script": false });
        let path = format!("{file}/settings");
        let reply = self.editor.send("PUT", &path, Some(body)).await;
        assert_eq!(reply.status, 200, "{}", reply.body);
        reply.json()
    }

    /// Makes a script the main one.
    pub async fn choose(&mut self, file: &str) {
        let body = json!({ "settings": as_it_comes(), "left_out": false, "main_script": true });
        let path = format!("{file}/settings");
        let reply = self.editor.send("PUT", &path, Some(body)).await;
        assert_eq!(reply.status, 200, "{}", reply.body);
    }

    /// The analysis of the run, as the front end gets it.
    pub async fn analysis(&mut self) -> Value {
        let reply = self.editor.get(&format!("{}/analysis", self.run)).await;
        assert_eq!(reply.status, 200, "{}", reply.body);
        reply.json()
    }

    pub async fn files(&mut self) -> Value {
        self.editor.get(&self.run).await.json()["files"].clone()
    }
}

pub fn path_of(file: &Value) -> String {
    format!("/api/files/{}", file["id"].as_str().unwrap())
}

pub async fn send(client: &mut Client, file: &str, number: usize, data: &[u8]) {
    let path = format!("{file}/parts/{number}");
    let reply = client.send_bytes("PUT", &path, data).await;
    assert_eq!(reply.status, 204, "part {number}: {}", reply.body);
}
