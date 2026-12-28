//! How the front end's files are served, with small sample files in place of a build.

use redthread_api::ReplacedText;
use redthread_service::Health;
use redthread_tests::{Client, Reply, TestServer, store};
use sqlx::postgres::{PgConnectOptions, PgPoolOptions};

const POLICY: &str = "default-src 'self'; script-src 'self' 'wasm-unsafe-eval'; \
                      base-uri 'none'; form-action 'none'; \
                      frame-ancestors 'none'; object-src 'none'";

fn header<'a>(reply: &'a Reply, name: &str) -> &'a str {
    reply.headers.get(name).map_or("", String::as_str)
}

async fn accepting(client: &Client, encodings: Option<&str>, path: &str) -> Reply {
    let mut client = client.clone();
    client.accept_encoding = encodings.map(str::to_owned);
    client.get(path).await
}

#[sqlx::test(migrations = false)]
async fn assets_are_kept_forever_and_the_page_never(_: PgPoolOptions, database: PgConnectOptions) {
    let client = TestServer::start(&database).await.client();

    let asset = accepting(&client, None, "/assets/app-abc123.js").await;
    assert_eq!((asset.status, asset.body.as_str()), (200, "the script"));
    assert_eq!(
        header(&asset, "cache-control"),
        "public, max-age=31536000, immutable"
    );
    assert_eq!(
        header(&asset, "content-type"),
        "text/javascript; charset=utf-8"
    );

    for path in ["/", "/sessions", "/a/page/that/no/build/knows", "/apiary"] {
        let page = accepting(&client, None, path).await;
        assert_eq!(
            (page.status, page.body.as_str()),
            (200, "<head></head>the page"),
            "{path}"
        );
        assert_eq!(header(&page, "cache-control"), "no-store", "{path}");
        assert_eq!(header(&page, "content-type"), "text/html; charset=utf-8");
    }
}

#[sqlx::test(migrations = false)]
async fn every_file_carries_the_security_headers(_: PgPoolOptions, database: PgConnectOptions) {
    let client = TestServer::start(&database).await.client();
    for path in ["/", "/sessions", "/assets/app-abc123.js", "/assets/gone.js"] {
        let reply = accepting(&client, None, path).await;
        assert_eq!(header(&reply, "content-security-policy"), POLICY, "{path}");
        assert_eq!(header(&reply, "x-content-type-options"), "nosniff");
    }
}

#[sqlx::test(migrations = false)]
async fn a_compressed_copy_is_sent_to_those_who_take_it(
    _: PgPoolOptions,
    database: PgConnectOptions,
) {
    let client = TestServer::start(&database).await.client();
    for (accepted, encoding, body) in [
        (Some("gzip, deflate, br"), "br", "the script, br"),
        (Some("br;q=0, gzip"), "gzip", "the script, gzip"),
        (Some("br;Q=0, gzip"), "gzip", "the script, gzip"),
        (Some("gzip;q=0.5"), "gzip", "the script, gzip"),
        (Some("deflate"), "", "the script"),
        (None, "", "the script"),
    ] {
        let reply = accepting(&client, accepted, "/assets/app-abc123.js").await;
        assert_eq!(
            (header(&reply, "content-encoding"), reply.body.as_str()),
            (encoding, body),
            "{accepted:?}"
        );
        assert_eq!(header(&reply, "vary"), "Accept-Encoding");
        assert_eq!(
            header(&reply, "content-type"),
            "text/javascript; charset=utf-8"
        );
    }
    let page = accepting(&client, Some("br"), "/sessions").await;
    assert_eq!(page.body, "the page, br");
    // Without a compressed copy, the file itself.
    let plain = accepting(&client, Some("br"), "/assets/plain.css").await;
    assert_eq!(
        (header(&plain, "content-encoding"), plain.body.as_str()),
        ("", "the style")
    );
}

#[sqlx::test(migrations = false)]
async fn replaced_lines_are_in_every_page(_: PgPoolOptions, database: PgConnectOptions) {
    let text = ReplacedText::parse(r#"{"toasts": "News"}"#).unwrap();
    let client = TestServer::start_with(&database, text).await.client();
    for path in ["/", "/sessions"] {
        // The compressed copy doesn't have them.
        let page = accepting(&client, Some("br"), path).await;
        assert_eq!(header(&page, "content-encoding"), "", "{path}");
        assert_eq!(header(&page, "content-security-policy"), POLICY, "{path}");
        assert_eq!(header(&page, "cache-control"), "no-store", "{path}");
        assert_eq!(header(&page, "content-type"), "text/html; charset=utf-8");
        assert_eq!(
            page.body,
            "<head><meta name=\"replaced-text\" \
             content=\"{&quot;toasts&quot;:&quot;News&quot;}\"></head>the page"
        );
    }
    let asset = accepting(&client, Some("br"), "/assets/app-abc123.js").await;
    assert_eq!(asset.body, "the script, br");
}

#[sqlx::test(migrations = false)]
async fn missing_files_and_reserved_paths_answer_404(_: PgPoolOptions, database: PgConnectOptions) {
    let client = TestServer::start(&database).await.client();
    for path in [
        "/api",
        "/api/nothing",
        "/mcp",
        "/mcp/tools",
        "/assets",
        "/assets/",
        "/assets/gone.js",
        "/assets/app-abc123.js.br",
        "/assets/../index.html",
    ] {
        let reply = accepting(&client, None, path).await;
        assert_eq!(
            (reply.status, reply.error()),
            (404, "not_found".into()),
            "{path}"
        );
    }
}

#[sqlx::test(migrations = false)]
async fn only_get_and_head_read_files(_: PgPoolOptions, database: PgConnectOptions) {
    let mut client = TestServer::start(&database).await.client();
    for path in ["/", "/assets/app-abc123.js", "/sessions"] {
        let reply = client.send("HEAD", path, None).await;
        assert_eq!((reply.status, reply.body.as_str()), (200, ""), "{path}");
        for method in ["POST", "PUT", "DELETE"] {
            let reply = client.send(method, path, None).await;
            assert!(
                [404, 405].contains(&reply.status),
                "{method} {path}: {}",
                reply.status
            );
            assert!(!reply.body.contains("the "), "{method} {path}");
        }
    }
}

#[sqlx::test(migrations = false)]
async fn a_worker_serves_no_front_end(_: PgPoolOptions, database: PgConnectOptions) {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let mut client = Client::new(listener.local_addr().unwrap());
    let router = redthread_api::worker(Health::new(store(&database).await));
    tokio::spawn(redthread_api::serve(
        listener,
        router,
        std::future::pending(),
    ));
    for path in ["/", "/sessions", "/assets/app-abc123.js"] {
        assert_eq!(client.get(path).await.status, 404, "{path}");
    }
}
