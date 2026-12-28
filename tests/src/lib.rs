//! Helpers for the tests that cover several crates: a server on a real port and a small client.
//! Not part of the product.
#![allow(clippy::unwrap_used, reason = "only tests use this crate")]

pub mod desk;
mod objects;

use std::borrow::Cow;
use std::collections::BTreeMap;
use std::net::SocketAddr;
use std::sync::Arc;
use std::time::Duration;

use jiff::SignedDuration;
use redthread_api::{PublicUrl, ReplacedText, WebSettings};
use redthread_core::{Role, WorkspaceId};
use redthread_service::{
    Files, Health, JwtKey, Limits, Operator, Queries, Reading, Service, WorkerJobs,
};
use redthread_storage::Store;
use redthread_storage::queue::{WorkerSettings, run_worker};
use serde_json::Value;
use sqlx::postgres::{PgConnectOptions, PgPoolOptions};
use sqlx::{ConnectOptions, PgPool};
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::watch;
use tokio::task::JoinHandle;

pub use objects::MemoryObjects;

/// The address the servers under test believe they have.
pub const PUBLIC_URL: &str = "http://test.localhost:4000";
/// The version of MCP that the server is made for.
pub const NEWEST_MCP: &str = "2026-07-28";
pub const JWT_KEY: &str = "a key for tests only, nothing to protect";
pub const PASSWORD: &str = "correct horse battery";
/// How long the servers under test keep a banished project.
pub const BANISHED: SignedDuration = SignedDuration::from_hours(30 * 24);
/// The biggest JTL the servers under test take.
pub const JTL_LIMIT: u64 = 256 * 1024 * 1024;
pub const CHROME: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 \
                          (KHTML, like Gecko) Chrome/140.0.0.0 Safari/537.36";

/// Stands in for a built front end, so that the tests need none.
fn sample_front_end(path: &str) -> Option<Cow<'static, [u8]>> {
    let content: &str = match path {
        "index.html" => "<head></head>the page",
        "index.html.br" => "the page, br",
        "assets/app-abc123.js" => "the script",
        "assets/app-abc123.js.br" => "the script, br",
        "assets/app-abc123.js.gz" => "the script, gzip",
        "assets/plain.css" => "the style",
        _ => return None,
    };
    Some(Cow::Borrowed(content.as_bytes()))
}

/// A migrated database with a server on it.
pub struct TestServer {
    pub address: SocketAddr,
    pub operator: Operator,
    pub service: Service,
    pub store: Store,
    pub objects: MemoryObjects,
    /// Send true to stop the worker's jobs.
    pub stop: watch::Sender<bool>,
    /// Send true to stop the server, which ends once it has answered everyone.
    pub close: watch::Sender<bool>,
    pub running: JoinHandle<std::io::Result<()>>,
    pool: PgPool,
}

pub async fn store(database: &PgConnectOptions) -> Store {
    let store = Store::connect(database.to_url_lossy().as_str(), 5)
        .await
        .unwrap();
    store.migrate().await.unwrap();
    store
}

const QUERIES: Queries = Queries {
    memory: 512 * 1024 * 1024,
    disk: 1024 * 1024 * 1024,
};

impl TestServer {
    pub async fn start(database: &PgConnectOptions) -> Self {
        Self::start_on(database, MemoryObjects::default(), ReplacedText::default()).await
    }

    /// With the lines that an operator replaces.
    pub async fn start_with(database: &PgConnectOptions, text: ReplacedText) -> Self {
        Self::start_on(database, MemoryObjects::default(), text).await
    }

    /// A second server on the same Postgres and S3.
    pub async fn start_another(&self, database: &PgConnectOptions) -> Self {
        Self::start_on(database, self.objects.clone(), ReplacedText::default()).await
    }

    async fn start_on(
        database: &PgConnectOptions,
        objects: MemoryObjects,
        text: ReplacedText,
    ) -> Self {
        let store = store(database).await;
        let files = Files {
            objects: Arc::new(objects.clone()),
            jtl_limit: JTL_LIMIT,
            queries: QUERIES,
            temporary: std::env::temp_dir(),
        };
        let service = Service::new(
            store.clone(),
            JwtKey::new(JWT_KEY).unwrap(),
            files,
            BANISHED,
        );
        let settings = WebSettings {
            public_url: PublicUrl::parse(PUBLIC_URL, false).unwrap(),
            // The client below plays the proxy, so a test can choose its address.
            trusted_proxies: [[127, 0, 0, 1].into()].into(),
            front_end: sample_front_end,
            text,
        };
        let close = watch::Sender::new(false);
        let router = redthread_api::server(
            service.clone(),
            Health::new(store.clone()),
            settings,
            close.subscribe(),
        );
        let live = service.clone();
        tokio::spawn(async move { live.follow_news().await });
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        let mut closed = close.subscribe();
        let running = tokio::spawn(redthread_api::serve(listener, router, async move {
            if closed.wait_for(|close| *close).await.is_err() {
                std::future::pending().await
            }
        }));
        Self {
            address,
            operator: Operator::new(store.clone()),
            service,
            store,
            objects,
            stop: watch::Sender::new(false),
            close,
            running,
            pool: PgPoolOptions::new()
                .max_connections(1)
                .connect_lazy_with(database.clone()),
        }
    }

    /// The code behind the jobs, to call without a queue.
    pub fn jobs(&self) -> WorkerJobs {
        WorkerJobs {
            store: self.store.clone(),
            session_retention: SignedDuration::from_hours(24),
            objects: Arc::new(self.objects.clone()),
            upload_retention: SignedDuration::from_hours(7 * 24),
            banished_retention: BANISHED,
            reading: Reading {
                folder: std::env::temp_dir(),
                jtl: Limits::JTL,
                jmx: Limits::JMX,
            },
            queries: QUERIES,
            stop: self.stop.subscribe(),
        }
    }

    /// Runs a worker until no file waits any more, and the last one is read.
    pub async fn work(&self) {
        let settings = WorkerSettings {
            concurrency: 4,
            recovery: Duration::from_secs(60),
            grace: Duration::from_secs(60),
        };
        let pool = self.pool.clone();
        // Those that are to be tried again later don't count.
        let due = "SELECT count(*) FROM graphile_worker._private_jobs WHERE run_at <= now()";
        let idle = async move {
            while sqlx::query_scalar::<_, i64>(due)
                .fetch_one(&pool)
                .await
                .unwrap()
                > 0
            {
                tokio::time::sleep(Duration::from_millis(20)).await;
            }
        };
        run_worker(&self.store, settings, self.jobs(), idle)
            .await
            .unwrap();
    }

    pub fn client(&self) -> Client {
        Client::new(self.address)
    }

    /// Adds someone with a workspace of their own, where they are an admin.
    pub async fn add_person(&self, name: &str) -> WorkspaceId {
        let email = format!("{name}@example.com");
        let workspace = format!("{name}'s workspace");
        self.operator.add_user(&email, PASSWORD).await.unwrap();
        let id = self.operator.create_workspace(&workspace).await.unwrap();
        self.operator
            .set_role(&email, &workspace, Role::Admin)
            .await
            .unwrap();
        id
    }

    /// Adds someone and logs them in.
    pub async fn person(&self, name: &str) -> Client {
        self.add_person(name).await;
        let mut client = self.client();
        let reply = client
            .log_in(&format!("{name}@example.com"), PASSWORD)
            .await;
        assert_eq!(reply.status, 204);
        client
    }
}

#[derive(Debug)]
pub struct Reply {
    pub status: u16,
    /// Names in lower case. Cookies are kept apart, since there can be several.
    pub headers: BTreeMap<String, String>,
    pub cookies: Vec<String>,
    pub body: String,
}

impl Reply {
    pub fn json(&self) -> Value {
        serde_json::from_str(&self.body).unwrap()
    }

    pub fn error(&self) -> String {
        self.json()["error"].as_str().unwrap().to_owned()
    }
}

/// A browser, as far as these tests need one: it keeps cookies and sends `Origin`.
#[derive(Clone, Debug)]
pub struct Client {
    pub server: SocketAddr,
    pub origin: Option<String>,
    pub address: String,
    pub user_agent: String,
    pub accept_encoding: Option<String>,
    pub cookies: BTreeMap<String, String>,
    /// The token of an AI agent.
    pub token: Option<String>,
    pub host: String,
    /// Sent as they are.
    pub headers: Vec<(String, String)>,
}

impl Client {
    pub fn new(server: SocketAddr) -> Self {
        Self {
            server,
            origin: Some(PUBLIC_URL.to_owned()),
            address: "192.0.2.1".to_owned(),
            user_agent: CHROME.to_owned(),
            accept_encoding: None,
            cookies: BTreeMap::new(),
            token: None,
            host: "test.localhost:4000".to_owned(),
            headers: Vec::new(),
        }
    }

    /// An AI agent, which is no browser: it has no cookies and sends no `Origin`.
    pub fn agent(server: SocketAddr, token: &str) -> Self {
        Self {
            origin: None,
            token: Some(token.to_owned()),
            ..Self::new(server)
        }
    }

    /// Creates a token as a person does on the sessions page. Gives its ID and the token.
    pub async fn create_token(&mut self, name: &str, public_only: bool) -> (String, String) {
        let body = serde_json::json!({ "name": name, "public_only": public_only });
        let reply = self.send("POST", "/api/tokens", Some(body)).await;
        assert_eq!(reply.status, 201, "{}", reply.body);
        let created = reply.json();
        let [id, token] = ["id", "token"].map(|key| created[key].as_str().unwrap().to_owned());
        (id, token)
    }

    /// One message to `/mcp`, as a client of the newest spec sends it.
    pub async fn mcp(&mut self, method: &str, mut params: Value) -> Reply {
        let meta = "io.modelcontextprotocol";
        params["_meta"] = serde_json::json!({
            format!("{meta}/protocolVersion"): NEWEST_MCP,
            format!("{meta}/clientInfo"): { "name": "test", "version": "1" },
            format!("{meta}/clientCapabilities"): {},
        });
        let mut headers = vec![("Mcp-Method".to_owned(), method.to_owned())];
        if let Some(name) = params["name"].as_str() {
            headers.push(("Mcp-Name".to_owned(), name.to_owned()));
        }
        self.mcp_as(NEWEST_MCP, method, params, headers).await
    }

    /// The same for a client that speaks this version, with what it sends beside the message.
    pub async fn mcp_as(
        &mut self,
        version: &str,
        method: &str,
        params: Value,
        mut headers: Vec<(String, String)>,
    ) -> Reply {
        for (name, value) in [
            ("Accept", "application/json, text/event-stream"),
            ("MCP-Protocol-Version", version),
        ] {
            headers.push((name.to_owned(), value.to_owned()));
        }
        self.headers = headers;
        let body =
            serde_json::json!({ "jsonrpc": "2.0", "id": 1, "method": method, "params": params });
        let reply = self.send("POST", "/mcp", Some(body)).await;
        self.headers.clear();
        reply
    }

    /// Calls a tool. Gives its answer, or the sentence that says why there is none.
    pub async fn tool(&mut self, name: &str, arguments: Value) -> Result<Value, String> {
        let params = serde_json::json!({ "name": name, "arguments": arguments });
        let reply = self.mcp("tools/call", params).await;
        assert_eq!(reply.status, 200, "{name}: {}", reply.body);
        let result = reply.json()["result"].clone();
        if result["isError"] == true {
            return Err(result["content"][0]["text"].as_str().unwrap().to_owned());
        }
        Ok(result["structuredContent"].clone())
    }

    pub async fn get(&mut self, path: &str) -> Reply {
        self.send("GET", path, None).await
    }

    pub async fn post(&mut self, path: &str) -> Reply {
        self.send("POST", path, None).await
    }

    pub async fn log_in(&mut self, email: &str, password: &str) -> Reply {
        let body = serde_json::json!({ "email": email, "password": password });
        self.send("POST", "/api/auth/login", Some(body)).await
    }

    pub async fn refresh(&mut self) -> Reply {
        self.post("/api/auth/refresh").await
    }

    /// Sends one request on its own connection and keeps the cookies of the reply.
    pub async fn send(&mut self, method: &str, path: &str, body: Option<Value>) -> Reply {
        let body = body.map(|body| body.to_string()).unwrap_or_default();
        self.exchange(method, path, body.as_bytes()).await.0
    }

    pub async fn send_bytes(&mut self, method: &str, path: &str, body: &[u8]) -> Reply {
        self.exchange(method, path, body).await.0
    }

    /// Like `get`, with the body as bytes, since a file need not be text.
    pub async fn download(&mut self, path: &str) -> (Reply, Vec<u8>) {
        self.exchange("GET", path, b"").await
    }

    /// Opens an answer that goes on, event by event.
    pub async fn follow(&self, path: &str) -> Events {
        let cookies: Vec<_> = self
            .cookies
            .iter()
            .map(|(k, v)| format!("{k}={v}"))
            .collect();
        let head = format!(
            "GET {path} HTTP/1.1\r\nHost: test.localhost:4000\r\nCookie: {}\r\n\r\n",
            cookies.join("; ")
        );
        let mut stream = BufReader::new(TcpStream::connect(self.server).await.unwrap());
        stream.write_all(head.as_bytes()).await.unwrap();
        let mut line = String::new();
        stream.read_line(&mut line).await.unwrap();
        assert!(line.contains(" 200 "), "{line}");
        while line != "\r\n" {
            line.clear();
            stream.read_line(&mut line).await.unwrap();
        }
        let text = String::new();
        Events { stream, text }
    }

    async fn exchange(&mut self, method: &str, path: &str, body: &[u8]) -> (Reply, Vec<u8>) {
        let mut head = format!(
            "{method} {path} HTTP/1.1\r\nHost: {}\r\nConnection: close\r\n\
             User-Agent: {}\r\nX-Forwarded-For: {}\r\nContent-Length: {}\r\n",
            self.host,
            self.user_agent,
            self.address,
            body.len()
        );
        if !body.is_empty() {
            head += "Content-Type: application/json\r\n";
        }
        if let Some(encodings) = &self.accept_encoding {
            head += &format!("Accept-Encoding: {encodings}\r\n");
        }
        if let Some(token) = &self.token {
            head += &format!("Authorization: Bearer {token}\r\n");
        }
        for (name, value) in &self.headers {
            head += &format!("{name}: {value}\r\n");
        }
        if let Some(origin) = &self.origin {
            head += &format!("Origin: {origin}\r\n");
        }
        if !self.cookies.is_empty() {
            let cookies: Vec<_> = self
                .cookies
                .iter()
                .map(|(k, v)| format!("{k}={v}"))
                .collect();
            head += &format!("Cookie: {}\r\n", cookies.join("; "));
        }
        let mut stream = TcpStream::connect(self.server).await.unwrap();
        stream
            .write_all(&[format!("{head}\r\n").as_bytes(), body].concat())
            .await
            .unwrap();
        let mut answer = Vec::new();
        stream.read_to_end(&mut answer).await.unwrap();
        let end = answer.windows(4).position(|four| four == b"\r\n\r\n");
        let content = answer.split_off(end.unwrap() + 4);
        let head = String::from_utf8(answer).unwrap();
        let reply = parse(&head, &String::from_utf8_lossy(&content));
        for cookie in &reply.cookies {
            let (name, value) = cookie.split(';').next().unwrap().split_once('=').unwrap();
            if value.is_empty() {
                self.cookies.remove(name);
            } else {
                self.cookies.insert(name.to_owned(), value.to_owned());
            }
        }
        (reply, content)
    }
}

/// Server-sent events, as a page gets them.
#[derive(Debug)]
pub struct Events {
    stream: BufReader<TcpStream>,
    text: String,
}

impl Events {
    /// The next event, or `None` at the end. Lines that only keep it open are left out.
    pub async fn next(&mut self) -> Option<(String, Value)> {
        loop {
            while let Some((event, rest)) = self.text.split_once("\n\n") {
                let (event, rest) = (event.to_owned(), rest.to_owned());
                self.text = rest;
                let field = |name| event.lines().find_map(|line| line.strip_prefix(name));
                if let (Some(name), Some(data)) = (field("event: "), field("data: ")) {
                    return Some((name.to_owned(), serde_json::from_str(data).unwrap()));
                }
            }
            let mut size = String::new();
            self.stream.read_line(&mut size).await.unwrap();
            let size = usize::from_str_radix(size.trim(), 16).unwrap();
            if size == 0 {
                return None;
            }
            let mut chunk = vec![0; size + 2];
            self.stream.read_exact(&mut chunk).await.unwrap();
            self.text += std::str::from_utf8(&chunk[..size]).unwrap();
        }
    }

    /// Fails when nothing comes within a second.
    pub async fn soon(&mut self) -> (String, Value) {
        let next = tokio::time::timeout(Duration::from_secs(1), self.next());
        next.await.expect("nothing came").expect("it ended")
    }

    /// What still comes, until nothing does for a while.
    pub async fn rest(&mut self) -> Vec<(String, Value)> {
        let mut found = Vec::new();
        let limit = Duration::from_millis(300);
        while let Ok(Some(event)) = tokio::time::timeout(limit, self.next()).await {
            found.push(event);
        }
        found
    }
}

fn parse(head: &str, body: &str) -> Reply {
    let mut lines = head.lines();
    let status = lines.next().unwrap().split(' ').nth(1).unwrap();
    let mut reply = Reply {
        status: status.parse().unwrap(),
        headers: BTreeMap::new(),
        cookies: Vec::new(),
        body: body.to_owned(),
    };
    for line in lines.filter(|line| !line.is_empty()) {
        let (name, value) = line.split_once(": ").unwrap();
        if name.eq_ignore_ascii_case("set-cookie") {
            reply.cookies.push(value.to_owned());
        } else {
            reply.headers.insert(name.to_lowercase(), value.to_owned());
        }
    }
    reply
}
