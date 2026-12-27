// The Redthread binary of a worktree: built, then run from a copy in its .dev/ folder. The copy's
// path is unique to the worktree, even when several share one build folder.
import { constants, copyFileSync, mkdirSync, renameSync } from "node:fs";
import { join } from "node:path";

import { testPassword } from "./config.mjs";
import { DevError } from "./errors.mjs";
import { exec, lastLines } from "./exec.mjs";
import { withLock } from "./lock.mjs";

export const binaryPath = (root) => join(root, ".dev", "redthread");
export const testUser = (name) => `${name}@example.com`;

export async function buildBinary(root) {
  process.stdout.write("Building the server.\n");
  // Another worktree with the same build folder could replace the binary before it is copied.
  await withLock("build", () => buildAndCopy(root), { timeout: 1_200_000 });
}

async function buildAndCopy(root) {
  const format = "--message-format=json-render-diagnostics";
  const result = await exec("cargo", ["build", "--package", "redthread", "--locked", format], {
    cwd: root,
    timeout: 1_200_000,
  });
  if (result.code !== 0) {
    throw new DevError(`The server didn't build.\n${lastLines(result.stderr, 20)}`);
  }
  const built = result.stdout
    .split("\n")
    .filter((line) => line.includes('"executable":"'))
    .map((line) => JSON.parse(line).executable)
    .at(-1);
  const target = binaryPath(root);
  mkdirSync(join(root, ".dev"), { recursive: true });
  // Renamed into place: macOS kills a program whose file is written over.
  copyFileSync(built, `${target}.new`, constants.COPYFILE_FICLONE);
  renameSync(`${target}.new`, target);
}

// Someone who can log in. Harmless when they exist already.
export async function addTestUser(entry, env) {
  const run = async (args, input = "") => {
    const result = await exec(binaryPath(entry.path), args, { cwd: entry.path, env, input });
    if (result.code !== 0 && !/already has an account|name is taken/.test(result.stderr)) {
      throw new DevError(`The test user couldn't be created.\n${lastLines(result.stderr, 3)}`);
    }
  };
  const email = testUser(entry.name);
  await run(["workspace", "create", "Dev"]);
  await run(["user", "add", email], `${testPassword}\n`);
  await run(["user", "set-role", email, "Dev", "admin"]);
}
