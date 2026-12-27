// Times the parser on `main` and on this branch, on the same JTL and one after the other.
// Slower is a warning, never a failure. `node scripts/benchmark.mjs` prints the table.
import { execFileSync } from "node:child_process";
import { copyFileSync, existsSync, mkdirSync, renameSync } from "node:fs";
import path from "node:path";

const root = path.resolve(import.meta.dirname, "..");
const folder = path.join(root, ".dev", "benchmark");
const BYTES = 200_000_000;
const RUNS = 5;
/** Smaller differences are noise. */
const SLOWER = 1.1;

const run = (cwd, command, ...args) =>
  execFileSync(command, args, {
    cwd,
    encoding: "utf8",
    stdio: ["ignore", "pipe", "pipe"],
    env: { ...process.env, CARGO_TARGET_DIR: path.join(root, "target") },
  });

/** Generated once, from the branch, and kept. */
function results() {
  const file = path.join(folder, `${BYTES}.jtl`);
  if (!existsSync(file)) {
    const testgen = ["run", "--release", "--locked", "--package", "redthread-testgen", "--"];
    run(root, "cargo", ...testgen, "--jtl-bytes", String(BYTES), "--out", folder);
    renameSync(path.join(folder, "results.jtl"), file);
  }
  return file;
}

/** The program that parses, built from a checkout. Null when that checkout doesn't have it. */
function build(checkout, name) {
  if (!existsSync(path.join(checkout, "crates/ingest/examples/parse.rs"))) return null;
  const args = ["build", "--release", "--locked", "--package", "redthread-ingest"];
  const format = "--message-format=json-render-diagnostics";
  const built = run(checkout, "cargo", ...args, "--example", "parse", format)
    .split("\n")
    .filter((line) => line.includes('"executable":"'))
    .map((line) => JSON.parse(line).executable)
    .at(-1);
  // Both checkouts build to the same place.
  const program = path.join(folder, `parse-${name}`);
  copyFileSync(built, program);
  return program;
}

function buildMain() {
  const checkout = path.join(folder, "main");
  const remove = () => {
    if (existsSync(checkout)) run(root, "git", "worktree", "remove", "--force", checkout);
  };
  remove();
  run(root, "git", "fetch", "--quiet", "origin", "main");
  run(root, "git", "worktree", "add", "--quiet", "--detach", checkout, "FETCH_HEAD");
  try {
    return build(checkout, "main");
  } finally {
    remove();
  }
}

export function table(main, branch) {
  const shown = (seconds) => (seconds === null ? "not there yet" : `${seconds.toFixed(3)} s`);
  const slower = main !== null && branch > main * SLOWER;
  const change = main === null ? "-" : `${(((branch - main) / main) * 100).toFixed(0)}%`;
  return [
    "| Benchmark | main | This branch | Change |",
    "|---|---|---|---|",
    `| Parse a 200 MB CSV JTL | ${shown(main)} | ${shown(branch)} | ${change}${slower ? ", slower" : ""} |`,
  ].join("\n");
}

/** The numbers as a Markdown table, or why there are none. */
export function benchmark() {
  try {
    mkdirSync(folder, { recursive: true });
    const file = results();
    const programs = [buildMain(), build(root, "branch")];
    const best = [null, null];
    for (let turn = 0; turn < RUNS; turn += 1) {
      for (const [index, program] of programs.entries()) {
        if (!program) continue;
        const seconds = Number.parseFloat(run(root, program, file));
        best[index] = Math.min(best[index] ?? seconds, seconds);
      }
    }
    return table(...best);
  } catch (error) {
    // The table goes on the pull request, and the reason holds paths of this machine.
    console.error(error.message);
    return "The benchmark didn't run. The machine that ran the checks shows why.";
  }
}

if (import.meta.main) console.log(benchmark());
