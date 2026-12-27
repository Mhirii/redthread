import { realpathSync } from "node:fs";
import { basename, resolve } from "node:path";

import { DevError } from "./errors.mjs";
import { exec } from "./exec.mjs";
import { environmentName } from "./names.mjs";

// Git hooks set GIT_* variables that would point us at another repository.
function cleanEnv() {
  return Object.fromEntries(Object.entries(process.env).filter(([key]) => !key.startsWith("GIT_")));
}

async function revParse(cwd, flag) {
  const result = await exec("git", ["rev-parse", flag], { cwd, env: cleanEnv() });
  if (result.code !== 0) throw new DevError("Run this inside a Redthread worktree.");
  return result.stdout.replace(/\r?\n$/, "");
}

export async function worktree(cwd = process.cwd()) {
  const root = realpathSync(await revParse(cwd, "--show-toplevel"));
  const gitDir = realpathSync(resolve(root, await revParse(root, "--git-dir")));
  const commonDir = realpathSync(resolve(root, await revParse(root, "--git-common-dir")));
  return { root, name: gitDir === commonDir ? "redthread" : environmentName(basename(root)) };
}
