// Runs checks side by side and shows the output of those that fail.
// `node scripts/check.mjs` runs the fast set, `--heavy` adds the heavy set, and names as arguments
// run only those.
import { spawn } from "node:child_process";
import path from "node:path";

const root = path.resolve(import.meta.dirname, "..");
const bin = "web/node_modules/.bin";
const scripts = "scripts .claude/hooks";

// `after` waits for one or more other checks, either for its result or because both need the same lock.
// The lines that match `shows` are printed even when the check passes.
const CHECKS = {
  rustfmt: { run: "cargo fmt --all --check" },
  clippy: { run: "cargo clippy --workspace --all-targets --locked -- -D warnings" },
  postgres: { run: "node scripts/dev/ensure-postgres.mjs" },
  "rust tests": {
    run: "node scripts/dev/rust-tests.mjs",
    after: ["clippy", "postgres"],
  },
  "rust licences": { run: "cargo deny --log-level error check licenses bans sources" },
  packages: { run: "pnpm --dir web install --frozen-lockfile" },
  oxfmt: {
    run: `cd web && node_modules/.bin/oxfmt --check && cd .. && ${bin}/oxfmt -c web/.oxfmtrc.json --check ${scripts}`,
    after: "packages",
  },
  oxlint: {
    run: `pnpm --dir web run lint && ${bin}/oxlint -c scripts/.oxlintrc.json --deny-warnings ${scripts}`,
    after: "packages",
  },
  tsc: { run: "pnpm --dir web run typecheck", after: "packages" },
  vitest: { run: "pnpm --dir web run test", after: "packages" },
  "bundle budget": {
    run: "pnpm --dir web run build && pnpm --dir web run budget",
    shows: /^Size/,
    after: "packages",
  },
  "npm licences": { run: "pnpm --dir web run licences", after: "packages" },
  "script tests": {
    run: "node --test 'scripts/*.test.mjs' 'scripts/dev/unit.test.mjs'",
    // The licences test reads the npm packages.
    after: "packages",
  },
  "worktree environments": {
    run: "node --test scripts/dev/environment.test.mjs",
    // It builds the server too, so it waits for the others to finish with cargo.
    after: ["packages", "rust tests"],
    heavy: true,
  },
  storage: {
    run: "node scripts/storage.mjs",
    after: ["rust tests", "worktree environments"],
    heavy: true,
  },
  replicas: {
    run: "node scripts/replicas.mjs",
    after: ["rust tests", "worktree environments", "storage"],
    heavy: true,
  },
  playwright: {
    run: "node scripts/e2e.mjs",
    // It builds both again, and the budget check writes the same front end files.
    after: ["packages", "bundle budget", "rust tests", "worktree environments", "replicas"],
    heavy: true,
  },
};

const heavy = process.argv.includes("--heavy");
const asked = process.argv.slice(2).filter((name) => name !== "--heavy");
const unknown = asked.filter((name) => !Object.hasOwn(CHECKS, name));
if (unknown.length > 0) {
  console.error(`Unknown check: ${unknown.join(", ")}. Known: ${Object.keys(CHECKS).join(", ")}`);
  process.exit(2);
}
const names =
  asked.length > 0 ? asked : Object.keys(CHECKS).filter((name) => heavy || !CHECKS[name].heavy);

const results = new Map();
function start(name) {
  if (results.has(name)) return results.get(name);
  const { run, after, shows } = CHECKS[name];
  const result = (async () => {
    const first = [after ?? []].flat().filter((other) => names.includes(other));
    const passed = await Promise.all(first.map((other) => start(other)));
    if (passed.includes(false)) {
      console.log(`  skipped  ${name}, because ${first[passed.indexOf(false)]} failed`);
      return false;
    }
    const began = Date.now();
    const chunks = [];
    const child = spawn("bash", ["-c", run], { cwd: root, stdio: ["ignore", "pipe", "pipe"] });
    child.stdout.on("data", (chunk) => chunks.push(chunk));
    child.stderr.on("data", (chunk) => chunks.push(chunk));
    const code = await new Promise((resolve) => child.on("close", resolve));
    const seconds = ((Date.now() - began) / 1000).toFixed(1);
    const output = Buffer.concat(chunks).toString();
    if (code === 0) {
      const shown = output.split("\n").filter((line) => shows?.test(line));
      console.log([`  ok       ${name} (${seconds} s)`, ...shown].join("\n           "));
    } else console.log(`  FAILED   ${name} (${seconds} s)\n\n${output}`);
    return code === 0;
  })();
  results.set(name, result);
  return result;
}

const passed = await Promise.all(names.map((name) => start(name)));
if (passed.includes(false)) {
  console.error("Some checks failed.");
  process.exit(1);
}
