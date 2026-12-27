// Runs the release set, asks for the manual checks, then creates the tag with the results in it.
import { execFileSync } from "node:child_process";
import { createInterface } from "node:readline/promises";

import { cleanCommit, output, runChecks, stop } from "./run-checks.mjs";
import { MANUAL, message, problem } from "./tag-results.mjs";

const version = process.argv[2] ?? "";
if (!/^v\d+\.\d+\.\d+(-[\w.]+)?$/.test(version)) stop("Usage: just release v1.2.3");
const commit = cleanCommit();
output("git", "fetch", "--quiet", "--tags", "origin", "main");
if (output("git", "rev-parse", "origin/main") !== commit) stop("Release from the latest main.");
if (output("git", "tag", "-l", version) !== "") stop(`Tag ${version} already exists.`);

const checks = await runChecks();
if (checks.some(({ result }) => result !== "passed")) stop("No tag: some checks failed.");

const manual = {};
const terminal = createInterface({ input: process.stdin, output: process.stdout });
for (const { name, optional } of MANUAL) {
  const choices = optional ? "yes, no, or none if you don't have one" : "yes or no";
  const answer = (await terminal.question(`Did "${name}" pass? (${choices}) `)).trim();
  if (answer === "yes") manual[name] = "passed";
  else if (optional && answer === "none") manual[name] = "not available";
  else stop(`No tag: "${name}" didn't pass.`);
}
terminal.close();

const names = checks.map(({ name }) => name);
const text = message(version, commit, names, manual);
const wrong = problem(text, commit);
if (wrong) stop(`No tag: ${wrong}.`);
execFileSync("git", ["tag", "--annotate", version, commit, "--file", "-"], { input: text });
console.log(`Created ${version}. To publish it: git push origin ${version}`);
