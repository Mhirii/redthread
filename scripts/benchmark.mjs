// Times the parser, the self-check, the analysis and opening a board on `main` and on this branch,
// one after the other. The first three take the same JTL.
// Slower is a warning, never a failure. `node scripts/benchmark.mjs` prints the table.
import { execFileSync } from "node:child_process";
import { randomBytes } from "node:crypto";
import { copyFileSync, existsSync, mkdirSync, renameSync } from "node:fs";
import path from "node:path";

import { postgres } from "./dev/config.mjs";
import { ensureContainers } from "./dev/docker.mjs";
import { createDatabase, dropDatabase } from "./dev/postgres.mjs";

const root = path.resolve(import.meta.dirname, "..");
const folder = path.join(root, ".dev", "benchmark");
const BYTES = 200_000_000;
const RUNS = 5;
/** Each is an example program that takes the JTL and its JMX, or an empty database, and prints
 *  seconds first. */
const PROGRAMS = [
  { name: "parse", crate: "ingest", in: "crates/ingest", title: "Parse a 200 MB CSV JTL" },
  {
    name: "check",
    crate: "script",
    in: "crates/script",
    title: "Match it, and check its dependencies",
  },
  {
    name: "analyze",
    crate: "analysis",
    in: "crates/analysis",
    title: "From the last file read to the incidents, without Postgres and S3",
  },
  {
    name: "open_board",
    crate: "tests",
    in: "tests",
    title: "Open a board of 200 cards",
    database: true,
  },
];
/** Smaller differences are noise. */
const SLOWER = 1.1;

/** Not shared: Cargo would take the libraries built from `main` for those of the branch. */
const target = (cwd) => path.join(cwd === root ? root : folder, "target");

const run = (cwd, command, ...args) =>
  execFileSync(command, args, {
    cwd,
    encoding: "utf8",
    stdio: ["ignore", "pipe", "pipe"],
    env: { ...process.env, CARGO_TARGET_DIR: target(cwd) },
  });

/** The JTL and its JMX. Generated once, from the branch, and kept. */
function files() {
  const file = path.join(folder, `${BYTES}.jtl`);
  const plan = path.join(folder, "script.jmx");
  const testgen = ["run", "--release", "--locked", "--package", "redthread-testgen", "--"];
  if (!existsSync(plan)) run(root, "cargo", ...testgen, "login-cascade", "--out", folder);
  if (!existsSync(file)) {
    run(root, "cargo", ...testgen, "--jtl-bytes", String(BYTES), "--out", folder);
    renameSync(path.join(folder, "results.jtl"), file);
  }
  return [file, plan];
}

/** A program, built from a checkout. Null when that checkout doesn't have it. */
function build(checkout, { name, crate, in: where }, version) {
  if (!existsSync(path.join(checkout, where, `examples/${name}.rs`))) return null;
  const args = ["build", "--release", "--locked", "--package", `redthread-${crate}`];
  const format = "--message-format=json-render-diagnostics";
  const built = run(checkout, "cargo", ...args, "--example", name, format)
    .split("\n")
    .filter((line) => line.includes('"executable":"'))
    .map((line) => JSON.parse(line).executable)
    .at(-1);
  const program = path.join(folder, `${name}-${version}`);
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
    return PROGRAMS.map((program) => build(checkout, program, "main"));
  } finally {
    remove();
  }
}

/** Runs a program with a database of its own. */
async function withDatabase(program) {
  const name = `redthread_benchmark_${randomBytes(6).toString("hex")}`;
  const { user, password, host, port } = postgres;
  await createDatabase(name);
  try {
    const DATABASE_URL = `postgres://${user}:${password}@${host}:${port}/${name}`;
    return execFileSync(program, { encoding: "utf8", env: { ...process.env, DATABASE_URL } });
  } finally {
    await dropDatabase(name);
  }
}

function row({ title }, [main, branch]) {
  const shown = (seconds) => (seconds === null ? "not there yet" : `${seconds.toFixed(3)} s`);
  const slower = main !== null && branch > main * SLOWER;
  const change = main === null ? "-" : `${(((branch - main) / main) * 100).toFixed(0)}%`;
  return `| ${title} | ${shown(main)} | ${shown(branch)} | ${change}${slower ? ", slower" : ""} |`;
}

/** The numbers as a Markdown table, or why there are none. */
export async function benchmark() {
  try {
    mkdirSync(folder, { recursive: true });
    await ensureContainers(root);
    const own = files();
    const mains = buildMain();
    const rows = [];
    for (const [at, program] of PROGRAMS.entries()) {
      const both = [mains[at], build(root, program, "branch")];
      const best = [null, null];
      for (let turn = 0; turn < RUNS; turn += 1) {
        for (const [index, one] of both.entries()) {
          if (!one) continue;
          const seconds = Number.parseFloat(
            program.database ? await withDatabase(one) : run(root, one, ...own),
          );
          best[index] = Math.min(best[index] ?? seconds, seconds);
        }
      }
      rows.push(row(program, best));
    }
    return ["| Benchmark | main | This branch | Change |", "|---|---|---|---|", ...rows].join("\n");
  } catch (error) {
    // The table goes on the pull request, and the reason holds paths of this machine.
    console.error(error.message);
    return "The benchmark didn't run. The machine that ran the checks shows why.";
  }
}

if (import.meta.main) console.log(await benchmark());
