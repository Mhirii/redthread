//! An update never loses data: old migrations stay as they are, and new ones work on full tables.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::Command;

use redthread_tests::store;
use sqlx::migrate::Migrator;
use sqlx::postgres::{PgConnectOptions, PgPoolOptions};
use sqlx::{AssertSqlSafe, PgPool};

const FOLDER: &str = "crates/storage/migrations";

/// File names and what is in them.
type Files = BTreeMap<String, String>;
type Row = serde_json::Map<String, serde_json::Value>;

/// Read when the test runs, not when it is built: worktrees can share a build folder.
fn root() -> PathBuf {
    PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap()).join("..")
}

fn git(arguments: &[&str]) -> String {
    let output = Command::new("git")
        .current_dir(root())
        .args(arguments)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "git {arguments:?} failed. This test needs `origin/main` and the history up to it.\n{}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8(output.stdout).unwrap()
}

fn files_at(commit: &str) -> Files {
    git(&["ls-tree", "--name-only", commit, &format!("{FOLDER}/")])
        .lines()
        .map(|path| {
            let name = path.rsplit('/').next().unwrap().to_owned();
            (name, git(&["show", &format!("{commit}:{path}")]))
        })
        .collect()
}

fn files_here(folder: &Path) -> Files {
    std::fs::read_dir(folder)
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .filter(|path| path.extension().is_some_and(|kind| kind == "sql"))
        .map(|path| {
            let name = path.file_name().unwrap().to_str().unwrap().to_owned();
            (name, std::fs::read_to_string(path).unwrap())
        })
        .collect()
}

fn version(name: &str) -> i64 {
    name.split('_').next().unwrap().parse().unwrap()
}

/// `shared` is where this branch left `main`, `main` is where `main` is now.
fn problems(shared: &Files, main: &Files, here: &Files) -> Vec<String> {
    let mut found = Vec::new();
    for (name, text) in main {
        // One that arrived on `main` after this branch left it may be missing here, not different.
        let missing_is_fine = !shared.contains_key(name);
        if here.get(name).map_or(!missing_is_fine, |now| now != text) {
            found.push(format!("{name} is on main, so it can't change any more"));
        }
    }
    let newest = main.keys().map(|name| version(name)).max().unwrap_or(0);
    let mut versions = Vec::new();
    for name in here.keys() {
        if versions.contains(&version(name)) {
            found.push(format!("{name} has the number of another one"));
        }
        versions.push(version(name));
        if !main.contains_key(name) && version(name) <= newest {
            found.push(format!(
                "{name} needs a number above {newest}, main's newest"
            ));
        }
    }
    found
}

#[test]
fn migrations_on_main_are_never_changed() {
    let shared = git(&["merge-base", "HEAD", "origin/main"]);
    let found = problems(
        &files_at(shared.trim()),
        &files_at("origin/main"),
        &files_here(&root().join(FOLDER)),
    );
    assert!(found.is_empty(), "{found:#?}");
}

#[test]
fn each_kind_of_change_is_noticed() {
    let files = |list: &[(&str, &str)]| -> Files {
        list.iter()
            .map(|(name, text)| ((*name).to_owned(), (*text).to_owned()))
            .collect()
    };
    let old = files(&[("0001_a.sql", "a")]);
    let ahead = files(&[("0001_a.sql", "a"), ("0002_b.sql", "b")]);
    let count = |main: &Files, here: &[(&str, &str)]| problems(&old, main, &files(here)).len();

    assert_eq!(count(&old, &[("0001_a.sql", "a")]), 0);
    assert_eq!(count(&old, &[("0001_a.sql", "a"), ("0002_c.sql", "c")]), 0);
    // `main` moved on and this branch adds nothing.
    assert_eq!(count(&ahead, &[("0001_a.sql", "a")]), 0);

    assert_eq!(count(&old, &[("0001_a.sql", "changed")]), 1);
    assert_eq!(count(&old, &[]), 1);
    // Both took the next number.
    assert_eq!(
        count(&ahead, &[("0001_a.sql", "a"), ("0002_c.sql", "c")]),
        1
    );
    // The same name with something else in it, or a branch built on one merged since.
    assert_eq!(
        count(&ahead, &[("0001_a.sql", "a"), ("0002_b.sql", "changed")]),
        1
    );
    assert_eq!(
        count(&ahead, &[("0001_a.sql", "a"), ("0002_b.sql", "b")]),
        0
    );
    let both = [("0002_c.sql", "c"), ("0002_d.sql", "d")];
    assert_eq!(count(&old, &[("0001_a.sql", "a"), both[0], both[1]]), 1);
}

async fn rows_per_table(pool: &PgPool) -> BTreeMap<String, Vec<Row>> {
    let tables: Vec<String> = sqlx::query_scalar(
        "SELECT tablename::text FROM pg_tables
         WHERE schemaname = 'public' AND tablename <> '_sqlx_migrations'",
    )
    .fetch_all(pool)
    .await
    .unwrap();
    let mut all = BTreeMap::new();
    for table in tables {
        let query = format!("SELECT to_jsonb(t)::text FROM \"{table}\" t");
        let rows: Vec<String> = sqlx::query_scalar(AssertSqlSafe(query))
            .fetch_all(pool)
            .await
            .unwrap();
        let rows = rows.iter().map(|row| serde_json::from_str(row).unwrap());
        all.insert(table, rows.collect());
    }
    all
}

/// Whether `now` has the same values, apart from columns that were added or dropped.
fn is_same_row(before: &Row, now: &Row) -> bool {
    before
        .iter()
        .all(|(column, value)| now.get(column).is_none_or(|other| other == value))
}

/// Runs the migrations one by one, and fills the new tables of each before the next.
#[sqlx::test(migrations = false)]
async fn migrations_keep_every_row(options: PgPoolOptions, database: PgConnectOptions) {
    let pool = options.connect_with(database.clone()).await.unwrap();
    let migrations = Migrator::new(root().join(FOLDER)).await.unwrap();
    for migration in migrations.iter() {
        let version = migration.version;
        let before = rows_per_table(&pool).await;
        if let Err(error) = migrations.run_to(version, &pool).await {
            panic!("migration {version} fails on filled tables: {error}");
        }
        let after = rows_per_table(&pool).await;
        for (table, rows) in before {
            let Some(now) = after.get(&table) else {
                panic!("migration {version} removed {table}");
            };
            for row in &rows {
                assert!(
                    now.len() >= rows.len() && now.iter().any(|other| is_same_row(row, other)),
                    "migration {version} lost or changed rows of {table}"
                );
            }
        }

        // A migration without new tables or columns to fill needs no file.
        let sample = root().join(format!("tests/filled/{version:04}.sql"));
        if sample.exists() {
            let sample = std::fs::read_to_string(sample).unwrap();
            sqlx::raw_sql(AssertSqlSafe(sample))
                .execute(&pool)
                .await
                .unwrap();
        }
        for (table, rows) in rows_per_table(&pool).await {
            assert!(
                !rows.is_empty(),
                "{table} is empty: add rows in tests/filled/{version:04}.sql"
            );
        }
    }
    // The ones built into the server are the same.
    store(&database).await;
}
