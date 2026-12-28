// Two servers behind plain round-robin and two workers, as real processes: a file is uploaded
// through both servers, the worker that reads it is killed, and the other one has to come to the
// same result as an undisturbed reading.
import { execFileSync, spawn } from "node:child_process";
import { randomBytes } from "node:crypto";
import { mkdtempSync, openAsBlob, statSync } from "node:fs";
import { rm } from "node:fs/promises";
import { createServer, request } from "node:http";
import { tmpdir } from "node:os";
import path from "node:path";
import { createInterface } from "node:readline";
import { isDeepStrictEqual } from "node:util";
import { setTimeout as sleep } from "node:timers/promises";

import { binaryPath, buildBinary } from "./dev/binary.mjs";
import { postgres, s3 } from "./dev/config.mjs";
import { ensureContainers } from "./dev/docker.mjs";
import { createDatabase, dropDatabase } from "./dev/postgres.mjs";
import { createBucket, deleteBucket } from "./dev/s3.mjs";

const root = path.resolve(import.meta.dirname, "..");
/** Enough for a few seconds of reading. */
const BYTES = 150_000_000;
const SETTINGS = { timezone: null, date_order: null, row_time: "start", accept_broken: false };

const id = randomBytes(6).toString("hex");
const database = `redthread_replicas_${id}`;
const bucket = `redthread-replicas-${id}`;
const folder = mkdtempSync(path.join(tmpdir(), "redthread-replicas-"));
const running = [];

/** Sends each request to the next server, as a load balancer without any memory does. */
const balancer = createServer((incoming, outgoing) => {
  const [next] = balancer.servers;
  balancer.servers.push(balancer.servers.shift());
  const { method, url, headers } = incoming;
  const passed = request({ host: "127.0.0.1", port: next, method, path: url, headers }, (reply) => {
    outgoing.writeHead(reply.statusCode, reply.headers);
    reply.pipe(outgoing);
  });
  passed.on("error", () => outgoing.destroy());
  incoming.pipe(passed);
});
balancer.servers = [];
await new Promise((resolve) => balancer.listen(0, "127.0.0.1", resolve));
const url = `http://localhost:${balancer.address().port}`;

const env = {
  PATH: process.env.PATH,
  DATABASE_URL: `postgres://${postgres.user}:${postgres.password}@${postgres.host}:${postgres.port}/${database}`,
  JWT_KEY: randomBytes(32).toString("hex"),
  API_PORT: "0",
  PUBLIC_URL: url,
  S3_ENDPOINT: s3.endpoint,
  S3_BUCKET: bucket,
  S3_ACCESS_KEY_ID: s3.accessKey,
  S3_SECRET_ACCESS_KEY: s3.secretKey,
  TEMP_FOLDER: folder,
  WORKER_RECOVERY_SECONDS: "5",
};

/** Starts a process and waits until its log has this message. */
async function start(mode, message) {
  const child = spawn(binaryPath(root), [mode], { env, stdio: ["ignore", "pipe", "inherit"] });
  const one = { child, mode, lines: [] };
  running.push(one);
  await new Promise((resolve, reject) => {
    child.once("close", () => reject(new Error(`a ${mode} stopped: ${one.lines.join("\n")}`)));
    createInterface({ input: child.stdout }).on("line", (line) => {
      one.lines.push(line);
      const { message: found, address } = JSON.parse(line);
      if (found !== message) return;
      if (address) balancer.servers.push(Number(address.split(":").at(-1)));
      resolve();
    });
  });
  return one;
}

const run = (args, input = "") =>
  execFileSync(binaryPath(root), args, { env, input, stdio: "pipe" });

let cookies = "";
async function call(method, route, body) {
  const raw = body instanceof Blob;
  const type = raw ? {} : { "content-type": "application/json" };
  const reply = await fetch(url + route, {
    method,
    headers: { origin: url, "x-redthread": "1", cookie: cookies, ...type },
    body: raw ? body : body && JSON.stringify(body),
  });
  const set = reply.headers.getSetCookie();
  if (set.length > 0) cookies = set.map((cookie) => cookie.split(";")[0]).join("; ");
  if (!reply.ok) throw new Error(`${method} ${route}: ${reply.status} ${await reply.text()}`);
  return reply.status === 204 ? null : reply.json();
}

/** A run in a project of its own. */
async function newRun(name) {
  const [workspace] = await call("GET", "/api/workspaces");
  const project = await call("POST", `/api/workspaces/${workspace.id}/projects`, { name });
  const inside = `/api/projects/${project.id}/campaigns`;
  const campaign = await call("POST", inside, { name: "Spring" });
  const made = await call("POST", `/api/campaigns/${campaign.id}/runs`, { name: null, kind: null });
  return made.id;
}

async function upload(runId, file) {
  const size = statSync(file).size;
  const about = { name: "results.jtl", size, injector: null, settings: SETTINGS };
  const made = await call("POST", `/api/runs/${runId}/files`, about);
  const content = await openAsBlob(file);
  for (const part of made.missing) {
    const from = (part - 1) * made.part_size;
    const piece = content.slice(from, from + made.part_size);
    await call("PUT", `/api/files/${made.id}/parts/${part}`, piece);
  }
  await call("POST", `/api/files/${made.id}/complete`);
}

/** Waits until the only file of a run is like this. */
async function until(runId, ready) {
  const deadline = Date.now() + 120_000;
  for (;;) {
    const [file] = (await call("GET", `/api/runs/${runId}`)).files;
    if (ready(file)) return file;
    if (Date.now() > deadline || ["refused", "failed"].includes(file.state)) {
      throw new Error(`the file is ${file.state} after ${file.bytes_read} bytes`);
    }
    await sleep(100);
  }
}

function check(right, what) {
  if (!right) throw new Error(what);
  console.log(`  ${what}`);
}

try {
  await ensureContainers(root);
  await buildBinary(root);
  const testgen = ["run", "--quiet", "--locked", "--package", "redthread-testgen", "--"];
  const options = ["--jtl-bytes", String(BYTES), "--out", folder];
  execFileSync("cargo", [...testgen, ...options], { cwd: root, stdio: "inherit" });
  await createDatabase(database);
  await createBucket(bucket);
  await start("server", "listening");
  await start("server", "listening");
  const password = randomBytes(12).toString("hex");
  run(["workspace", "create", "Test"]);
  run(["user", "add", "ada@example.com"], `${password}\n`);
  run(["user", "set-role", "ada@example.com", "Test", "admin"]);
  await call("POST", "/api/auth/login", { email: "ada@example.com", password });

  // Nobody reads yet, so the file waits.
  const results = path.join(folder, "results.jtl");
  const disturbed = await newRun("Disturbed");
  await upload(disturbed, results);
  await start("worker", "worker started");
  await start("worker", "worker started");
  const workers = running.filter(({ mode }) => mode === "worker");
  const started = ({ lines }) => lines.filter((line) => line.includes("reading started")).length;
  await until(disturbed, ({ state, bytes_read }) => state === "reading" && bytes_read > 0);
  const [victim] = workers.filter((worker) => started(worker) > 0);
  const [other] = workers.filter((worker) => worker !== victim);
  victim.child.kill("SIGKILL");
  const survived = await until(disturbed, ({ state }) => state === "read");
  check(started(victim) === 1 && started(other) === 1, "the other worker took over, once");

  const calm = await newRun("Calm");
  await upload(calm, results);
  const undisturbed = await until(calm, ({ state }) => state === "read");
  check(
    isDeepStrictEqual(survived.outcome, undisturbed.outcome),
    `both readings have the same ${survived.outcome.rows} rows`,
  );
} finally {
  const ends = running.map(({ child }) => {
    if (child.exitCode !== null || child.signalCode !== null) return null;
    const end = new Promise((resolve) => child.once("close", resolve));
    child.kill("SIGTERM");
    return end;
  });
  await Promise.all(ends);
  balancer.closeAllConnections();
  balancer.close();
  await deleteBucket(bucket);
  await dropDatabase(database);
  await rm(folder, { recursive: true });
}
