// Runs the fast and heavy sets, and posts the result on the pull request, tied to the commit.
import { execFileSync } from "node:child_process";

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
  "A newer commit makes this result out of date.",
].join("\n");
execFileSync("gh", ["pr", "comment", pull.url, "--body-file", "-"], { input: body });

const state = passed ? "success" : "failure";
const status = [`state=${state}`, "context=merge-check", `description=Local heavy set ${verdict}`];
output("gh", "api", `repos/{owner}/{repo}/statuses/${commit}`, ...status.flatMap((s) => ["-f", s]));

console.log(`merge-check ${verdict}, posted on ${pull.url}`);
process.exit(passed ? 0 : 1);
