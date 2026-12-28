// Installs Redthread as the README says, with empty volumes, and takes a run from the upload to the
// results. Everything it makes has names of its own, and is removed at the end.
//
// It builds the image. With REDTHREAD_VERSION, it takes that version, which has to be on this
// machine. `NAME=value` arguments are added to the settings: S3_ENDPOINT=http://rustfs:1 shows what
// happens when the file storage can't be reached.
import { execFileSync, spawn } from "node:child_process";
import { randomBytes, randomInt } from "node:crypto";
import { mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { createServer } from "node:net";
import { tmpdir } from "node:os";
import path from "node:path";
import { setTimeout as sleep } from "node:timers/promises";

import { Client } from "./client.mjs";
import { lastLines } from "./dev/exec.mjs";

const root = path.resolve(import.meta.dirname, "..");
const id = randomBytes(4).toString("hex");
const project = `smoke-${id}`;
const secret = () => randomBytes(32).toString("hex");
const ready = process.env.REDTHREAD_VERSION;
const version = ready || project;

const freePort = () =>
  new Promise((resolve, reject) => {
    const server = createServer();
    server.once("error", reject);
    server.listen(0, "127.0.0.1", () => {
      const { port } = server.address();
      server.close(() => resolve(port));
    });
  });

const folder = mkdtempSync(path.join(tmpdir(), "redthread-smoke-"));
const file = path.join(folder, "settings");
const port = await freePort();
const url = `http://localhost:${port}`;
const network = `10.214.${randomInt(256)}`;
const settings = {
  PUBLIC_URL: url,
  POSTGRES_PASSWORD: secret(),
  JWT_KEY: secret(),
  S3_ACCESS_KEY_ID: secret(),
  S3_SECRET_ACCESS_KEY: secret(),
  REDTHREAD_VERSION: version,
  REDTHREAD_PORT: port,
  REDTHREAD_SUBNET: `${network}.0/28`,
  REDTHREAD_GATEWAY: `${network}.1`,
  REDTHREAD_SETTINGS: file,
};
const more = process.argv.slice(2).map((one) => /^(\w+)=(.*)$/.exec(one)?.slice(1));
if (more.includes(undefined)) {
  console.error("Usage: node scripts/smoke.mjs [NAME=value ...]");
  process.exit(2);
}
Object.assign(settings, Object.fromEntries(more));
const lines = Object.entries(settings).map(([name, value]) => `${name}=${value}\n`);
writeFileSync(file, lines.join(""), { mode: 0o600 });

// Compose takes a variable of the shell before one of the file.
const mine = /^(REDTHREAD|COMPOSE|POSTGRES|S3)_|^(PUBLIC_URL|JWT_KEY|TRUSTED_PROXIES)$/;
const env = Object.fromEntries(Object.entries(process.env).filter(([name]) => !mine.test(name)));

let current = null;
/** Runs docker, and gives what it prints. */
function docker(args, { input = "", show = false } = {}) {
  return new Promise((resolve, reject) => {
    const child = spawn("docker", args, { env });
    current = child;
    const chunks = [];
    for (const stream of [child.stdout, child.stderr]) {
      stream.on("data", (chunk) => chunks.push(chunk));
      if (show) stream.pipe(process.stderr, { end: false });
    }
    child.stdin.on("error", () => {});
    child.stdin.end(input);
    child.once("error", reject);
    child.once("close", (code) => {
      const text = Buffer.concat(chunks).toString();
      if (code === 0) resolve(text);
      else reject(new Error(lastLines(text, 10)));
    });
  });
}
const installed = ["compose", "--project-name", project, "--env-file", file];
installed.push("--file", path.join(root, "deploy/compose.yaml"));
const compose = (args, options) => docker([...installed, ...args], options);
/** One of Redthread's own commands, as in the README. */
const redthread = (args, input) =>
  compose(["exec", "--no-TTY", "redthread", "redthread", ...args], { input });

async function step(what, work) {
  const began = Date.now();
  try {
    const result = await work();
    console.log(`  ok       ${what} (${((Date.now() - began) / 1000).toFixed(1)} s)`);
    return result;
  } catch (error) {
    throw new Error(`Failed to ${what}: ${error.message}`, { cause: error });
  }
}

async function answers() {
  const deadline = Date.now() + 60_000;
  for (;;) {
    const reply = await fetch(`${url}/readyz`).catch(() => null);
    if (reply?.ok) return;
    if (Date.now() > deadline) throw new Error("no answer in time");
    await sleep(200);
  }
}

async function check() {
  if (!ready) await step("build the image", () => compose(["build"], { show: true }));
  await step("start Compose", () => compose(["up", "--detach", "--no-build"]));
  await step("get an answer", answers);
  const page = await step("open the page", () => fetch(url).then((reply) => reply.text()));
  if (!page.includes("/assets/")) throw new Error("The page of the front end isn't in the image");
  const password = randomBytes(12).toString("hex");
  const email = "ada@example.com";
  await step("create a workspace and a person", async () => {
    await redthread(["workspace", "create", "Smoke"]);
    await redthread(["user", "add", email], `${password}\n`);
    await redthread(["user", "set-role", email, "Smoke", "admin"]);
  });
  const ada = new Client(url);
  await step("log in", () => ada.logIn(email, password));
  await step("make a run", () => {
    const testgen = ["run", "--quiet", "--locked", "--package", "redthread-testgen", "--"];
    const options = ["login-cascade", "--out", folder];
    execFileSync("cargo", [...testgen, ...options], { cwd: root, stdio: "inherit" });
  });
  const run = await step("create the run", () => ada.newRun("Smoke"));
  await step("upload the results and the script", async () => {
    await ada.upload(run, path.join(folder, "results.jtl"));
    await ada.upload(run, path.join(folder, "script.jmx"));
  });
  await step("read both files", () => ada.until(run, ({ state }) => state === "read"));
  await step("match the script with the results", async () => {
    const { elements } = await ada.matched(run);
    if (elements.length === 0) throw new Error("the script has no elements");
  });
}

async function removeAll() {
  try {
    await compose(["down", "--volumes", "--remove-orphans"]);
    if (!ready)
      await docker(["image", "rm", `ghcr.io/mhirii/redthread:${version}`]).catch(() => {});
  } finally {
    rmSync(folder, { recursive: true, force: true });
  }
}
let removed;
/** Once, also when it is interrupted while something fails. */
const cleanUp = () => (removed ??= removeAll());

for (const signal of ["SIGINT", "SIGTERM"]) {
  process.once(signal, async () => {
    current?.kill();
    await cleanUp();
    process.exit(130);
  });
}

try {
  await check();
  console.log("Redthread installs, and reads a run.");
} catch (error) {
  console.error(error.message);
  // IDs only, like all of Redthread's logs.
  const logs = await compose(["logs", "--no-color", "--tail", "15"]).catch(() => "");
  console.error(logs);
  process.exitCode = 1;
} finally {
  await cleanUp();
}
