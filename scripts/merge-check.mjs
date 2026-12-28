// Runs the fast and heavy sets and the benchmark, and posts the result on the pull request, tied to the commit.
import { execFileSync } from "node:child_process";

import { benchmark } from "./benchmark.mjs";
import { cleanCommit, output, runChecks, stop } from "./run-checks.mjs";

const commit = cleanCommit();
const branch = output("git", "branch", "--show-current");
const [pull] = JSON.parse(
  output(
    "gh",
    "pr",
    "list",
    "--head",
    branch,
    "--state",
    "open",
    "--json",
    "number,headRefOid,url",
  ),
);
if (!pull) stop(`No open pull request for ${branch}.`);
if (pull.headRefOid !== commit) stop(`${pull.url} isn't at ${commit}. Push first.`);

const checks = await runChecks();
const numbers = await benchmark();
if (cleanCommit() !== commit) stop("The commit changed during the checks. Run them again.");
const passed = checks.every(({ result }) => result === "passed");
const verdict = passed ? "passed" : "failed";

const body = [
  `**merge-check ${verdict}** on ${commit}`,
  "",
  "| Check | Result | Time |",
  "|---|---|---|",
  ...checks.map(({ name, result, seconds }) => `| ${name} | ${result} | ${seconds ?? "-"} s |`),
  "",
  numbers,
  "",
  "A newer commit makes this result out of date.",
].join("\n");
execFileSync("gh", ["pr", "comment", pull.url, "--body-file", "-"], { input: body });

console.log(`merge-check ${verdict}, posted on ${pull.url}`);
process.exit(passed ? 0 : 1);
