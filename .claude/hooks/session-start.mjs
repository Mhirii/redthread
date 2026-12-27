// SessionStart: turns on the git hooks, and starts the environment of a linked worktree.
import { spawnSync } from "node:child_process";
import path from "node:path";

const root = path.resolve(import.meta.dirname, "../..");
const run = (command, args) => spawnSync(command, args, { cwd: root, encoding: "utf8" });
const git = (...args) => run("git", args).stdout.trim();

run("sh", ["scripts/install-hooks.sh"]);

const folders = git("rev-parse", "--path-format=absolute", "--git-dir", "--git-common-dir");
const [own, shared] = folders.split("\n");
if (own === shared) process.exit(0);

const { status, stdout, stderr } = run("node", ["scripts/dev/dev.mjs", "start"]);
const additionalContext =
  status === 0
    ? `${stdout.trim().split("\n").at(-1)}. Say this in your first reply, and use this address in your own tests.`
    : `This worktree's environment didn't start. Say this in your first reply:\n${stderr.trim()}`;
console.log(
  JSON.stringify({ hookSpecificOutput: { hookEventName: "SessionStart", additionalContext } }),
);
