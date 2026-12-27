// The git hooks and the Claude Code hooks refuse what they should and allow normal work.
import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import {
  chmodSync,
  cpSync,
  mkdirSync,
  mkdtempSync,
  realpathSync,
  rmSync,
  symlinkSync,
  writeFileSync,
} from "node:fs";
import { tmpdir } from "node:os";
import path from "node:path";
import { after, before, describe, test } from "node:test";

const root = path.resolve(import.meta.dirname, "..");
// Git sets GIT_* when it runs a hook. They would point the tests at the real repo.
const clean = Object.fromEntries(
  Object.entries(process.env).filter(([name]) => !name.startsWith("GIT_")),
);

let repo;
let env;
const run = (command, args, options = {}) =>
  spawnSync(command, args, { cwd: repo, encoding: "utf8", env, ...options });
const git = (...args) => run("git", args);
const write = (file, text) => {
  mkdirSync(path.dirname(path.join(repo, file)), { recursive: true });
  writeFileSync(path.join(repo, file), text);
};

before(() => {
  repo = realpathSync(mkdtempSync(path.join(tmpdir(), "redthread-hooks-")));
  for (const folder of [".githooks", ".claude/hooks", "scripts"]) {
    cpSync(path.join(root, folder), path.join(repo, folder), { recursive: true });
  }
  // `just check` is replaced: running the real one here would never end.
  write("bin/just", '#!/bin/sh\necho "ran: just $*"\n');
  chmodSync(path.join(repo, "bin/just"), 0o755);
  env = { ...clean, PATH: `${repo}/bin:${clean.PATH}` };
  git("init", "--quiet", "--initial-branch=work");
  git("config", "user.name", "Test");
  git("config", "user.email", "test@example.test");
  git("config", "core.hooksPath", ".githooks");
  git("init", "--quiet", "--bare", "remote.git");
  git("remote", "add", "origin", "./remote.git");
  write(".gitignore", "/bin/\n/remote.git/\n");
  git("add", ".gitignore");
  const first = git("commit", "-m", "First commit");
  assert.equal(first.status, 0, first.stderr);
  git("-c", "core.hooksPath=/dev/null", "push", "--quiet", "origin", "work:main");
});

after(() => rmSync(repo, { recursive: true, force: true }));

describe("commit", () => {
  const commit = (file, text, message) => {
    write(file, text);
    git("add", file);
    const result = git("commit", "-m", message);
    git("reset", "--quiet", "--hard");
    return result;
  };

  test("a normal commit is allowed", () => {
    const result = commit("notes.txt", "hello\n", "Add notes");
    assert.equal(result.status, 0, result.stderr);
  });

  test("a secret is refused", () => {
    // Put together here, so this file doesn't hold something that looks like a secret.
    const secret = ["ghp", "x7Kq2mWv9RtB4nLz8YcJ5hDf3GsA6pEu1TiQ"].join("_");
    const result = commit("config.txt", `token = "${secret}"\n`, "Add config");
    assert.notEqual(result.status, 0);
    assert.match(result.stderr, /secret/);
    assert.doesNotMatch(result.stderr + result.stdout, new RegExp(secret));
  });

  for (const [what, message] of [
    ["Claude", "Add notes with Claude"],
    ["Anthropic", "Add notes\n\nMade by anthropic"],
    ["a co-author", "Add notes\n\nCo-Authored-By: Someone <someone@example.test>"],
    ["a long title", `Add ${"very ".repeat(20)}long notes`],
  ]) {
    test(`a message with ${what} is refused`, () => {
      const result = commit(`${what}.txt`, "hello\n", message);
      assert.notEqual(result.status, 0);
      assert.match(result.stderr, /refused/);
    });
  }

  test("a branch naming an AI is refused", () => {
    git("switch", "--quiet", "--create", "claude/notes");
    const result = commit("branch.txt", "hello\n", "Add notes");
    git("switch", "--quiet", "work");
    assert.match(result.stderr, /names an AI/);
  });

  test("badly formatted Rust is refused", () => {
    const result = commit("bad.rs", "fn main( ) { }\n", "Add code");
    assert.notEqual(result.status, 0);
    assert.match(result.stderr, /cargo fmt/);
  });
});

describe("push", () => {
  test("a branch is pushed after the checks", () => {
    const result = git("push", "origin", "work");
    assert.equal(result.status, 0, result.stderr);
    assert.match(result.stdout + result.stderr, /ran: just check/);
  });

  for (const target of ["work:main", ":main", "+work:refs/heads/main"]) {
    test(`a push of ${target} is refused`, () => {
      const result = git("push", "origin", target);
      assert.notEqual(result.status, 0);
      assert.match(result.stderr, /main only changes through a pull request/);
    });
  }

  test("a branch naming an AI is refused", () => {
    assert.match(git("push", "origin", "work:claude/work").stderr, /names an AI/);
  });

  test("a commit made without the hooks is still checked", () => {
    git("-c", "core.hooksPath=/dev/null", "commit", "--allow-empty", "-m", "Thanks Claude");
    const result = git("push", "origin", "work");
    git("reset", "--quiet", "--hard", "HEAD~1");
    assert.match(result.stderr, /mentions Claude/);
  });
});

describe("Claude Code before an edit", () => {
  const decide = (tool_name, tool_input) => {
    const result = run("sh", [".claude/hooks/run.sh", "before-edit.mjs"], {
      input: JSON.stringify({ tool_name, tool_input, cwd: repo }),
    });
    assert.equal(result.status, 0, result.stderr);
    return result.stdout === ""
      ? "allowed"
      : JSON.parse(result.stdout).hookSpecificOutput.permissionDecision;
  };
  const writeTool = (file, content = "x") =>
    decide("Write", { file_path: path.join(repo, file), content });
  const bash = (command) => decide("Bash", { command });
  const manifest = '[package]\nname = "a"\n\n[lints]\nworkspace = true\n';

  before(() => {
    write("crates/a/tests/expected/one.json", "{}");
    write("crates/a/src/snapshots/one.snap", "x");
    write("crates/a/Cargo.toml", manifest);
    write("deny.toml", "x");
    symlinkSync(path.join(repo, "deny.toml"), path.join(repo, "link.toml"));
  });

  for (const file of [
    ".github/workflows/pr.yml",
    ".githooks/pre-commit",
    ".claude/settings.json",
    ".claude/hooks/before-edit.mjs",
    "deny.toml",
    "link.toml",
    "web/.oxlintrc.json",
    "web/src/board/.oxlintrc.json",
    "web/scripts/budget.mjs",
    "scripts/check.mjs",
    "justfile",
    "crates/a/tests/expected/one.json",
    "crates/a/src/snapshots/one.snap",
  ]) {
    test(`changing ${file} asks`, () => assert.equal(writeTool(file), "ask"));
  }

  for (const file of [
    "crates/a/src/lib.rs",
    "web/src/App.tsx",
    "docs/quality.md",
    "scripts/dev/dev.mjs",
    "crates/a/tests/expected/new.json",
  ]) {
    test(`writing ${file} is allowed`, () => assert.equal(writeTool(file), "allowed"));
  }

  test("only the lint sections of a manifest are protected", () => {
    const edit = (old_string, new_string) =>
      decide("Edit", { file_path: path.join(repo, "crates/a/Cargo.toml"), old_string, new_string });
    assert.equal(edit('name = "a"', 'name = "b"'), "allowed");
    assert.equal(edit("workspace = true", "workspace = false"), "ask");
  });

  for (const command of [
    "sed -i '' s/a/b/ deny.toml",
    "echo x > .github/workflows/pr.yml",
    "cd web && rm ../deny.toml; rm deny.toml",
    "cat a | tee -a justfile",
    "git checkout main -- deny.toml",
    "bash -c 'cp a deny.toml'",
    `node -e "fs.writeFileSync('deny.toml', '')"`,
    "cargo insta accept",
    "INSTA_UPDATE=always cargo test",
    "cd web && pnpm exec vitest -u",
  ]) {
    test(`\`${command}\` asks`, () => assert.equal(bash(command), "ask"));
  }

  for (const command of [
    "git commit --no-verify -m x",
    "git commit -nm x",
    "git push --no-verify",
    "git -c core.hooksPath=/dev/null commit -m x",
    "just check || git commit --no-verify",
  ]) {
    test(`\`${command}\` is denied`, () => assert.equal(bash(command), "deny"));
  }

  for (const command of [
    "cat deny.toml",
    "grep -n ask .claude/settings.json 2>/dev/null",
    "git add deny.toml && git commit -m 'Never use --no-verify'",
    "git log -n 5",
    "just check 2>&1 | tail -5",
    "sed -n 1,5p justfile > notes.txt",
    "rm notes.txt",
  ]) {
    test(`\`${command}\` is allowed`, () => assert.equal(bash(command), "allowed"));
  }
});

describe("Claude Code after an edit", () => {
  const afterEdit = (file) =>
    run("sh", [".claude/hooks/run.sh", "after-edit.mjs"], {
      input: JSON.stringify({ tool_input: { file_path: path.join(repo, file) }, cwd: repo }),
    });

  test("a Rust file gets formatted", () => {
    write("loose.rs", "fn main( ) { }\n");
    const result = afterEdit("loose.rs");
    assert.equal(result.status, 0, result.stderr);
    assert.equal(run("cat", ["loose.rs"]).stdout, "fn main() {}\n");
  });

  test("clippy reports a problem in the changed crate", () => {
    write("lint/src/lib.rs", "pub fn f(x: Option<u8>) -> u8 {\n    x.unwrap()\n}\n");
    write("Cargo.toml", '[workspace]\nmembers = ["lint"]\nresolver = "3"\n');
    write(
      "lint/Cargo.toml",
      '[package]\nname = "lint"\nedition = "2024"\n[lints.clippy]\nunwrap_used = "deny"\n',
    );
    const result = afterEdit("lint/src/lib.rs");
    assert.equal(result.status, 2);
    assert.match(result.stderr, /unwrap/);
  });

  test("other files are left alone", () => {
    write("notes.md", "* a\n");
    assert.equal(afterEdit("notes.md").status, 0);
  });
});
