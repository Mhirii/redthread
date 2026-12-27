// Runs the Rust tests, one worktree at a time. sqlx names each throwaway database after its test
// alone, so two worktrees on the shared Postgres would drop each other's.
import { spawn } from "node:child_process";
import path from "node:path";

import { withLock } from "./lock.mjs";

const run = () =>
  new Promise((resolve, reject) => {
    const child = spawn("cargo", ["nextest", "run", "--workspace", "--locked"], {
      cwd: path.resolve(import.meta.dirname, "..", ".."),
      stdio: "inherit",
    });
    child.on("error", reject);
    child.on("close", (code) => resolve(code ?? 1));
  });

process.exitCode = await withLock("rust-tests", run, { timeout: 1_800_000 });
