// Runs the fast and heavy sets for `just merge-check` and `just release`.
import { execFileSync, spawn } from "node:child_process";
import path from "node:path";

const root = path.resolve(import.meta.dirname, "..");

export const output = (command, ...args) =>
  execFileSync(command, args, { cwd: root, encoding: "utf8" }).trim();

export function stop(why) {
  console.error(why);
  process.exit(1);
}

/** The commit to check. Stops when there are uncommitted changes, since the result is tied to it. */
export function cleanCommit() {
  if (output("git", "status", "--porcelain") !== "") stop("Commit or remove your changes first.");
  return output("git", "rev-parse", "HEAD");
}

/** Resolves to [{ name, result, seconds }]. */
export async function runChecks() {
  const child = spawn("node", ["scripts/check.mjs", "--heavy"], {
    cwd: root,
    stdio: ["ignore", "pipe", "inherit"],
  });
  let text = "";
  child.stdout.on("data", (chunk) => {
    text += chunk;
    process.stdout.write(chunk);
  });
  const code = await new Promise((resolve) => child.on("close", resolve));
  const results = [
    ...text.matchAll(/^ {2}(ok|FAILED|skipped) +([^(,\n]+?)(?: \(([\d.]+) s\)|,.*)$/gm),
  ];
  const checks = results.map(([, result, name, seconds]) => ({
    name,
    result: result === "ok" ? "passed" : result.toLowerCase(),
    seconds,
  }));
  if (checks.length === 0) stop("The checks didn't run.");
  if ((code === 0) !== checks.every(({ result }) => result === "passed")) {
    stop("The checks and their exit code disagree.");
  }
  return checks;
}
