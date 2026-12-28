// Two servers behind plain round-robin and two workers, as real processes: a file is uploaded
// through both servers, the worker that reads it is killed, and the other one has to come to the
// same result as an undisturbed reading, and the same with one that analyzes a run. And two people
// change one board through both servers, one of which is stopped on the way.
import { execFileSync, spawn } from "node:child_process";
import { randomBytes, randomUUID } from "node:crypto";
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
import { createBucket, deleteBucket, listKeys } from "./dev/s3.mjs";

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
  passed.on("error", (error) => {
    // A load balancer leaves out a server that is gone.
    if (error.code === "ECONNREFUSED") {
      balancer.servers = balancer.servers.filter((port) => port !== next);
    }
    outgoing.destroy();
  });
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

/** One person on the board of a campaign: what their page shows, and what they do. */
class Editor {
  constructor(campaign, cookie) {
    this.path = `/api/campaigns/${campaign}/board`;
    this.headers = { origin: url, "x-redthread": "1", cookie };
    this.page = { seq: 0, problems: {} };
    this.opened = 0;
    this.done = new AbortController();
  }
  /** Follows the board, and opens it again whenever it ends. */
  async follow() {
    while (!this.done.signal.aborted) {
      try {
        await this.once();
      } catch {
        // A server that stopped, or the end.
      }
      await sleep(50);
    }
  }
  async once() {
    const { signal } = this.done;
    const reply = await fetch(url + this.path, { headers: this.headers, signal });
    if (!reply.ok) throw new Error(`the board answered ${reply.status}`);
    let text = "";
    for await (const piece of reply.body.pipeThrough(new TextDecoderStream())) {
      const events = (text + piece).split("\n\n");
      text = events.pop();
      for (const event of events) this.hear(event);
    }
  }
  hear(event) {
    const [, name] = /^event: (.*)$/m.exec(event) ?? [];
    const [, data] = /^data: (.*)$/m.exec(event) ?? [];
    if (!data) return;
    const news = JSON.parse(data);
    if (name === "board") {
      this.opened += 1;
      this.page = news.board;
      return;
    }
    this.page.seq = news.seq;
    for (const [key, problem] of Object.entries(news.changes.problems)) {
      if (problem) this.page.problems[key] = problem;
      else delete this.page.problems[key];
    }
  }
  /** Sends the same batch until a server answers, as a page does. */
  async send(what, body) {
    const content = JSON.stringify({ batch: randomUUID(), ...body });
    const headers = { ...this.headers, "content-type": "application/json" };
    for (;;) {
      try {
        const reply = await fetch(`${url}${this.path}/${what}`, {
          method: "POST",
          headers,
          body: content,
        });
        if (reply.ok) return (await reply.json()).seq;
        throw new Error(`${what}: ${reply.status}`);
      } catch (error) {
        if (!(error instanceof TypeError)) throw error;
        await sleep(20);
      }
    }
  }
  /** Adds problems, and takes back every fourth. Gives those that have to stay. */
  async work(times, halfway) {
    const stay = [];
    for (let number = 0; number < times; number += 1) {
      if (number === times / 2) halfway();
      const added = randomUUID();
      const op = { type: "add_problem", id: added, name: `Problem ${number}`, place: null };
      await this.send("changes", { ops: [op] });
      if (number % 4 === 3) await this.send("undo", {});
      else stay.push(added);
    }
    return stay;
  }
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

/** Waits until the results of a run are analyzed, and returns what they show. */
async function analyzed(runId) {
  const deadline = Date.now() + 120_000;
  for (;;) {
    const { state, result } = await call("GET", `/api/runs/${runId}/analysis`);
    if (state === "read") return result;
    if (Date.now() > deadline || ["refused", "failed"].includes(state)) {
      throw new Error(`the analysis is ${state}`);
    }
    await sleep(100);
  }
}

/** Waits until a worker analyzes a run, and returns that worker. */
async function analyst(runId, workers) {
  const deadline = Date.now() + 120_000;
  const started = (line) => line.includes("analysis started") && line.includes(runId);
  for (;;) {
    const found = workers.find(({ lines }) => lines.some(started));
    if (found) return found;
    if (Date.now() > deadline) throw new Error("no worker started the analysis");
    await sleep(10);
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
  run(["user", "add", "ben@example.com"], `${password}\n`);
  run(["user", "set-role", "ben@example.com", "Test", "edit"]);
  await call("POST", "/api/auth/login", { email: "ben@example.com", password });
  const bens = cookies;
  cookies = "";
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
  const read = Date.now();
  const shown = await analyzed(disturbed);
  const seconds = ((Date.now() - read) / 1000).toFixed(1);
  console.log(`  ${seconds} s from the last file read to the result`);

  const third = await start("worker", "worker started");
  const calm = await newRun("Calm");
  await upload(calm, results);
  const undisturbed = await until(calm, ({ state }) => state === "read");
  check(
    isDeepStrictEqual(survived.outcome, undisturbed.outcome),
    `both readings have the same ${survived.outcome.rows} rows`,
  );

  const second = await analyst(calm, [other, third]);
  second.child.kill("SIGKILL");
  check(isDeepStrictEqual(await analyzed(calm), shown), "another worker came to the same result");
  const said = (what, { lines }) =>
    lines.some((line) => line.includes(what) && line.includes(calm));
  const others = [other, third].filter((worker) => worker !== second);
  check(
    !said("analysis done", second) && others.some((worker) => said("analysis done", worker)),
    "it was not the one that was killed",
  );
  const keys = await listKeys(bucket);
  const count = (part) => keys.filter((key) => key.includes(`/${part}/${calm}/`)).length;
  check(count("rows") === 3 && count("analyses") === 1, "S3 holds one set of rows");
  const [{ id: project }] = await call("GET", "/api/projects");
  const [{ id: campaign }] = await call("GET", `/api/projects/${project}/campaigns`);
  const editors = [cookies, bens].map((cookie) => new Editor(campaign, cookie));
  const pages = editors.map((editor) => editor.follow());
  const [leaving] = running.filter(({ mode }) => mode === "server");
  const stopped = new Promise((resolve) => leaving.child.once("close", resolve));
  let asked = 0;
  const stay = await Promise.all(
    editors.map((editor, index) =>
      editor.work(40, () => {
        if (index > 0) return;
        asked = Date.now();
        leaving.child.kill("SIGTERM");
      }),
    ),
  );
  await stopped;
  check(Date.now() - asked < 30_000, "a server with open boards stopped in time");
  const last = await editors[0].send("changes", {
    ops: [{ type: "add_problem", id: randomUUID(), name: "The last", place: null }],
  });
  const deadline = Date.now() + 10_000;
  while (editors.some(({ page }) => page.seq < last) && Date.now() < deadline) await sleep(50);
  for (const editor of editors) editor.done.abort();
  await Promise.all(pages);
  const [hers, his] = editors.map(({ page }) => Object.keys(page.problems).toSorted());
  check(isDeepStrictEqual(hers, his), "both people ended with the same board");
  check(
    hers.length === stay.flat().length + 1 && stay.flat().every((added) => hers.includes(added)),
    `nothing was lost or done twice in ${last} changes`,
  );
  check(
    editors.some(({ opened }) => opened > 1),
    "a page moved to the other server",
  );
  check(last === 101, "every change has its own position");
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
