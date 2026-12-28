//! Dependencies go one way. See "Workspace layout" in docs/architecture.md.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::process::Command;

use serde_json::Value;

/// Crates that do I/O or start a runtime. `core` must not reach any of them.
const IO_CRATES: &[&str] = &[
    "async-std",
    "axum",
    "hyper",
    "mio",
    "object_store",
    "reqwest",
    "rustix",
    "smol",
    "socket2",
    "sqlx",
    "tokio",
    "tokio-postgres",
];

/// Standard library modules that do I/O. `core` must not name any of them.
const IO_MODULES: &[&str] = &["env", "fs", "io", "net", "os", "process", "thread"];

/// Package name to the names of its direct dependencies.
type Graph = BTreeMap<String, BTreeSet<String>>;

fn reachable(graph: &Graph, from: &str) -> BTreeSet<String> {
    let mut seen = BTreeSet::new();
    let mut todo = vec![from.to_owned()];
    while let Some(name) = todo.pop() {
        for dependency in graph.get(&name).into_iter().flatten() {
            if seen.insert(dependency.clone()) {
                todo.push(dependency.clone());
            }
        }
    }
    seen
}

fn violations(graph: &Graph) -> Vec<String> {
    let mut found = Vec::new();
    for (name, dependencies) in graph {
        let is = |suffix: &str| name.strip_prefix("redthread-") == Some(suffix);
        if (is("api") || is("mcp")) && dependencies.contains("redthread-storage") {
            found.push(format!("{name} must call service, never storage"));
        }
        let ours = name.starts_with("redthread");
        if ours && !is("analysis") {
            for dependency in dependencies.iter().filter(|d| d.starts_with("datafusion")) {
                found.push(format!(
                    "{name} uses {dependency}, only analysis may use DataFusion"
                ));
            }
        }
        if is("core") {
            for dependency in reachable(graph, name) {
                if IO_CRATES.contains(&dependency.as_str()) || dependency.starts_with("redthread-")
                {
                    found.push(format!("{name} must do no I/O, but reaches {dependency}"));
                }
            }
        }
    }
    found
}

fn io_modules_in(source: &str) -> Vec<&'static str> {
    let compact: String = source.split_whitespace().collect();
    IO_MODULES
        .iter()
        .copied()
        .filter(|module| {
            compact.match_indices("std::").any(|(at, prefix)| {
                let rest = &compact[at + prefix.len()..];
                if let Some(group) = rest.strip_prefix('{') {
                    let group = group.split(';').next().unwrap_or_default();
                    group
                        .split(|c: char| !(c.is_alphanumeric() || c == '_'))
                        .any(|word| word == *module)
                } else {
                    rest.split(|c: char| !(c.is_alphanumeric() || c == '_'))
                        .next()
                        == Some(*module)
                }
            })
        })
        .collect()
}

/// Read when the test runs, not when it is built: worktrees can share a build folder.
fn root() -> PathBuf {
    Path::new(&std::env::var("CARGO_MANIFEST_DIR").unwrap())
        .parent()
        .unwrap()
        .to_owned()
}

fn metadata() -> Value {
    let output = Command::new(std::env::var("CARGO").unwrap())
        .args(["metadata", "--format-version", "1", "--locked"])
        .current_dir(root())
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    serde_json::from_slice(&output.stdout).unwrap()
}

/// Built from the declared dependencies, so an optional one counts too.
/// Development dependencies don't ship, so they are left out.
fn real_graph() -> Graph {
    metadata()["packages"]
        .as_array()
        .unwrap()
        .iter()
        .map(|package| {
            let dependencies = package["dependencies"]
                .as_array()
                .unwrap()
                .iter()
                .filter(|dependency| dependency["kind"] != "dev")
                .map(|dependency| dependency["name"].as_str().unwrap().to_owned())
                .collect();
            (package["name"].as_str().unwrap().to_owned(), dependencies)
        })
        .collect()
}

fn graph(edges: &[(&str, &[&str])]) -> Graph {
    edges
        .iter()
        .map(|(name, dependencies)| {
            let dependencies = dependencies.iter().map(|d| (*d).to_owned()).collect();
            ((*name).to_owned(), dependencies)
        })
        .collect()
}

#[test]
fn workspace_follows_the_rules() {
    assert_eq!(violations(&real_graph()), Vec::<String>::new());
}

#[test]
fn workspace_has_every_documented_crate() {
    let graph = real_graph();
    for name in [
        "core", "ingest", "script", "analysis", "storage", "service", "report", "api", "mcp",
        "physics", "testgen",
    ] {
        assert!(
            graph.contains_key(&format!("redthread-{name}")),
            "crates/{name} is missing"
        );
    }
    assert!(graph.contains_key("redthread"), "bins/redthread is missing");
}

#[test]
fn every_crate_uses_the_workspace_lints() {
    let metadata = metadata();
    for member in metadata["packages"].as_array().unwrap() {
        if !member["source"].is_null() {
            continue;
        }
        let manifest = std::fs::read_to_string(member["manifest_path"].as_str().unwrap()).unwrap();
        assert!(
            manifest.contains("[lints]\nworkspace = true"),
            "{} doesn't use the workspace lints",
            member["name"]
        );
    }
}

#[test]
fn core_names_no_io_module() {
    let mut folders = vec![root().join("crates/core/src")];
    while let Some(folder) = folders.pop() {
        for entry in std::fs::read_dir(folder).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                folders.push(path);
            } else {
                let source = std::fs::read_to_string(&path).unwrap();
                assert_eq!(
                    io_modules_in(&source),
                    Vec::<&str>::new(),
                    "{}",
                    path.display()
                );
            }
        }
    }
}

/// Whether a person or their agent did something is said in one place, `AuthContext::actor`.
#[test]
fn only_the_login_says_who_acts() {
    let mut folders: Vec<_> = ["service", "api", "mcp"]
        .iter()
        .map(|name| root().join(format!("crates/{name}/src")))
        .collect();
    let mut found = Vec::new();
    while let Some(folder) = folders.pop() {
        for entry in std::fs::read_dir(folder).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                folders.push(path);
                continue;
            }
            let source = std::fs::read_to_string(&path).unwrap();
            let compact: String = source.split_whitespace().collect();
            let builds = ["Actor::Person{", "Actor::Agent{"].iter().any(|actor| {
                let mut uses = compact.split(actor).skip(1);
                // With dots it only looks at one.
                uses.any(|rest| !rest.starts_with(".."))
            });
            if builds {
                found.push(path.strip_prefix(root()).unwrap().display().to_string());
            }
        }
    }
    assert_eq!(found, ["crates/service/src/auth.rs"]);
}

#[test]
fn storage_behind_service_is_allowed() {
    let graph = graph(&[
        ("redthread-api", &["redthread-service"]),
        ("redthread-service", &["redthread-storage"]),
        ("redthread-analysis", &["datafusion"]),
    ]);
    assert_eq!(violations(&graph), Vec::<String>::new());
}

#[test]
fn forbidden_dependencies_are_found() {
    for (name, dependencies) in [
        ("redthread-api", &["redthread-storage"]),
        ("redthread-mcp", &["redthread-storage"]),
        ("redthread-service", &["datafusion"]),
        ("redthread-core", &["tokio"]),
        ("redthread-core", &["redthread-storage"]),
    ] {
        let graph = graph(&[(name, dependencies)]);
        assert_eq!(violations(&graph).len(), 1, "{name} -> {dependencies:?}");
    }
}

#[test]
fn indirect_io_in_core_is_found() {
    let graph = graph(&[("redthread-core", &["helper"]), ("helper", &["tokio"])]);
    assert_eq!(violations(&graph).len(), 1);
}

#[test]
fn io_modules_are_found() {
    assert_eq!(io_modules_in("use std::fs::File;"), ["fs"]);
    assert_eq!(io_modules_in("use std::{collections, net};"), ["net"]);
    assert_eq!(
        io_modules_in("use std::collections::BTreeMap;"),
        Vec::<&str>::new()
    );
}
