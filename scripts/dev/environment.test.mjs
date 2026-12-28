// The real thing: Docker, Caddy and pnpm, on a throwaway copy of this tree with
// its own Caddy on free ports and its own state folder.
import assert from "node:assert/strict";
import { execFile, execFileSync, spawn } from "node:child_process";
import {
  appendFileSync,
  copyFileSync,
  existsSync,
  mkdirSync,
  mkdtempSync,
  readFileSync,
  realpathSync,
  rmSync,
  writeFileSync,
} from "node:fs";
import { createServer as createHttpServer, get as openRequest } from "node:http";
import { createServer } from "node:net";
import { tmpdir } from "node:os";
import { dirname, join } from "node:path";
import { after, before, describe, it } from "node:test";
import { setTimeout as sleep } from "node:timers/promises";
import { fileURLToPath } from "node:url";

import { testUser } from "./binary.mjs";
import { buildRoute } from "./caddy.mjs";
import { testPassword } from "./config.mjs";
import { httpRequest } from "./http.mjs";
import { bucketName, databaseName } from "./names.mjs";
import { databaseExists, dropDatabase } from "./postgres.mjs";
import { inspect } from "./process.mjs";
import { bucketExists, deleteBucket, listKeys, putObject } from "./s3.mjs";

const source = fileURLToPath(new URL("../..", import.meta.url));
const temp = realpathSync(mkdtempSync(join(tmpdir(), "redthread-dev-test-")));
const repo = join(temp, "repo");
const state = join(temp, "state");
const unique = `rt-test-${process.pid}-${Date.now().toString(36)}`;
const [one, two, three] = ["one", "two", "three"].map((suffix) => `${unique}-${suffix}`);

const env = {
  ...Object.fromEntries(Object.entries(process.env).filter(([key]) => !key.startsWith("GIT_"))),
  REDTHREAD_DEV_STATE: state,
  // The copies share this tree's build folder, so only our own crates are built again.
  CARGO_TARGET_DIR: process.env.CARGO_TARGET_DIR ?? join(source, "target"),
};
let port;
let adminUrl;
let caddy;
let foreign;

const folderOf = (name) => join(temp, name);
const entryFile = (name) => join(state, "envs", `${name}.json`);
const entryOf = (name) => JSON.parse(readFileSync(entryFile(name), "utf8"));
const pidsOf = (name) => Object.values(entryOf(name).processes).map((record) => record.pid);

// What Vite sometimes does while its folder is being deleted.
const writeCacheBack = (name) => {
  for (const place of [["node_modules", ".vite"], [".vite"], [".tanstack"]]) {
    const cache = join(folderOf(name), "web", ...place);
    mkdirSync(cache, { recursive: true });
    writeFileSync(join(cache, "written-by-the-test"), "");
  }
};

const git = (cwd, ...args) =>
  execFileSync(
    "git",
    [
      "-c",
      "user.name=test",
      "-c",
      "user.email=test@example.invalid",
      "-c",
      "commit.gpgsign=false",
      "-c",
      "core.hooksPath=/dev/null",
      ...args,
    ],
    { cwd, env, stdio: "pipe", encoding: "utf8" },
  );

function dev(name, args, extra = {}) {
  const script = join(folderOf(name), "scripts", "dev", "dev.mjs");
  return new Promise((resolve) => {
    execFile(
      process.execPath,
      [script, ...args],
      // From a folder below the root: it works from anywhere in a worktree.
      { cwd: join(folderOf(name), "web"), env: { ...env, ...extra }, timeout: 300_000 },
      (error, stdout, stderr) => resolve({ code: error?.code ?? 0, stdout, stderr }),
    );
  });
}

async function succeed(name, ...args) {
  const result = await dev(name, args);
  assert.equal(result.code, 0, `${args.join(" ")} ${name}:\n${result.stdout}${result.stderr}`);
  return result.stdout;
}

const freePort = () =>
  new Promise((resolve) => {
    const server = createServer().listen(0, "127.0.0.1", () => {
      const { port: found } = server.address();
      server.close(() => resolve(found));
    });
  });

const admin = (path, options) => httpRequest(new URL(path, adminUrl), options);
const servers = async () => JSON.parse((await admin("/config/apps/http/servers")).body);
const routeIds = async () =>
  (await servers()).srv0.routes.map((route) => route["@id"] ?? "catch-all");
const foreignRoute = async () => (await admin("/id/somebody-else")).body;
const get = (name, path) =>
  httpRequest(`http://127.0.0.1:${port}${path}`, {
    headers: { host: `${name}.localhost:${port}` },
  });

const logIn = async (name, user) => {
  const response = await httpRequest(`http://127.0.0.1:${port}/api/auth/login`, {
    method: "POST",
    headers: {
      host: `${name}.localhost:${port}`,
      origin: `http://${name}.localhost:${port}`,
      "content-type": "application/json",
    },
    body: JSON.stringify({ email: testUser(user), password: testPassword }),
  });
  return response.status;
};

// The answer of the real server, never Vite's.
const apiIsUp = async (name) => (await get(name, "/api/me")).status === 401;

function firstEvent(name) {
  return new Promise((resolve, reject) => {
    const request = openRequest(
      `http://127.0.0.1:${port}/api/events`,
      { headers: { host: `${name}.localhost:${port}` }, signal: AbortSignal.timeout(10_000) },
      (response) => {
        response.once("data", (chunk) => {
          request.destroy();
          resolve({ type: response.headers["content-type"], data: String(chunk) });
        });
      },
    );
    request.on("error", reject);
  });
}

// Processes whose command line names something inside this folder, plus
// whatever an entry recorded.
function processesIn(folder) {
  return execFileSync("ps", ["-A", "-ww", "-o", "pid=,command="], { encoding: "utf8" })
    .split("\n")
    .filter((line) => line.includes(`${folder}/`) || line.includes(` ${folder}`));
}

async function allDead(pids) {
  for (const pid of pids) assert.equal(await inspect(pid), null, `process ${pid} is still running`);
}

async function assertNothingLeft(name, pids = []) {
  await allDead(pids);
  assert.deepEqual(processesIn(folderOf(name)), []);
  assert.equal(existsSync(entryFile(name)), false, "registry entry left");
  assert.equal((await routeIds()).includes(`redthread-dev-${name}`), false, "route left");
  assert.equal(await databaseExists(databaseName(name)), false, "database left");
  assert.equal(await bucketExists(bucketName(name)), false, "bucket left");
}

async function until(check, what, timeout = 30_000) {
  const deadline = Date.now() + timeout;
  while (!(await check())) {
    assert.ok(Date.now() < deadline, `timed out waiting for ${what}`);
    await sleep(250);
  }
}

before(async () => {
  const files = execFileSync("git", ["ls-files", "-co", "--exclude-standard", "-z"], {
    cwd: source,
    env,
    encoding: "utf8",
  });
  for (const file of files.split("\0").filter(Boolean)) {
    if (file.startsWith("local-data/") || !existsSync(join(source, file))) continue;
    mkdirSync(dirname(join(repo, file)), { recursive: true });
    copyFileSync(join(source, file), join(repo, file));
  }
  git(repo, "init", "-q", "-b", "main");
  git(repo, "add", "-A");
  git(repo, "commit", "-q", "-m", "copy");
  for (const name of [one, two, three])
    git(repo, "worktree", "add", "-q", "-b", name, folderOf(name));

  port = await freePort();
  adminUrl = `http://127.0.0.1:${await freePort()}`;
  Object.assign(env, { REDTHREAD_CADDY_ADMIN: adminUrl, REDTHREAD_DEV_PORT: String(port) });
  const respond = (body, extra) => ({
    ...extra,
    handle: [{ handler: "static_response", status_code: 404, body }],
  });
  const config = {
    admin: { listen: new URL(adminUrl).host, config: { persist: false } },
    apps: {
      http: {
        servers: {
          srv0: {
            listen: [`127.0.0.1:${port}`, `[::1]:${port}`],
            automatic_https: { disable: true },
            routes: [
              respond("theirs", {
                "@id": "somebody-else",
                match: [{ host: ["elsewhere.localhost"] }],
                terminal: true,
              }),
              respond("nothing here"),
            ],
          },
        },
      },
    },
  };
  writeFileSync(join(temp, "caddy.json"), JSON.stringify(config));
  caddy = spawn("caddy", ["run", "--config", join(temp, "caddy.json")], {
    env: {
      ...env,
      XDG_CONFIG_HOME: join(temp, "caddy-config"),
      XDG_DATA_HOME: join(temp, "caddy-data"),
    },
    stdio: "ignore",
  });
  await until(async () => (await admin("/config/").catch(() => null))?.status === 200, "Caddy");
  foreign = await foreignRoute();
});

after(async () => {
  const problems = [];
  const attempt = async (work) => {
    try {
      await work();
    } catch (error) {
      problems.push(error.message);
    }
  };
  for (const name of [one, two, three]) {
    if (existsSync(entryFile(name)) && existsSync(folderOf(name)))
      await attempt(() => dev(name, ["stop", "--remove"]));
  }
  // Whatever a failed test left behind.
  for (const name of [one, two, three]) {
    await attempt(async () => {
      if (!existsSync(entryFile(name))) return;
      for (const pid of pidsOf(name)) process.kill(-pid, "SIGKILL");
    });
  }
  for (const line of processesIn(temp))
    await attempt(() => process.kill(Number(line.trim().split(" ")[0]), "SIGKILL"));
  for (const name of [one, two, three]) {
    await attempt(() => dropDatabase(databaseName(name)));
    await attempt(() => deleteBucket(bucketName(name)));
  }
  caddy?.kill();
  rmSync(temp, { recursive: true, force: true, maxRetries: 5 });
  assert.deepEqual(
    problems.filter((text) => !text.includes("ESRCH")),
    [],
  );
});

describe("worktree environments", () => {
  it("starts two at the same moment, each with its own of everything", async () => {
    const outputs = await Promise.all([succeed(one, "start"), succeed(two, "start")]);
    for (const [index, name] of [one, two].entries()) {
      assert.equal(
        outputs[index].trimEnd().split("\n").at(-1),
        `This worktree is at http://${name}.localhost:${port}`,
      );
      assert.equal(await apiIsUp(name), true);
      const mcp = await get(name, "/mcp");
      assert.deepEqual([mcp.status, JSON.parse(mcp.body)], [404, { error: "not_found" }]);
      // Each test user exists in one database only, so this shows whose server answers.
      assert.equal(await logIn(name, name), 204);
      assert.equal(await logIn(name, name === one ? two : one), 401);
      assert.match((await get(name, "/")).body, /\/@vite\/client/);
      assert.equal((await get(name, "/api/nothing")).status, 404);
      assert.equal(await databaseExists(databaseName(name)), true);
      assert.equal(await bucketExists(bucketName(name)), true);
      const written = readFileSync(join(folderOf(name), ".dev", "env"), "utf8");
      assert.ok(written.includes(`/${databaseName(name)}\n`));
      assert.ok(written.includes(`S3_BUCKET=${bucketName(name)}\n`));
    }
    const ports = [one, two].flatMap((name) => Object.values(entryOf(name).ports));
    assert.equal(new Set(ports).size, 4);
    assert.ok(ports.every((value) => value >= 7700 && value <= 7799));
    const listed = JSON.parse(await succeed(one, "list", "--json"));
    assert.deepEqual(
      listed.map((row) => [row.name, row.status]),
      [
        [one, "running"],
        [two, "running"],
      ],
    );
    assert.equal(await foreignRoute(), foreign);
    assert.equal((await routeIds()).at(-1), "catch-all");
  });

  // Until task 9 brings real ones, a small server sends them behind the same kind of route.
  it("passes live events on at once", async () => {
    const name = `${unique}-events`;
    const events = createHttpServer((request, response) => {
      response.writeHead(200, { "content-type": "text/event-stream", "cache-control": "no-cache" });
      let count = 0;
      const timer = setInterval(() => response.write(`data: ${++count}\n\n`), 1_000);
      response.on("close", () => clearInterval(timer));
    });
    await new Promise((resolve) => events.listen(0, "127.0.0.1", resolve));
    const route = buildRoute(name, { api: events.address().port, web: 1 });
    try {
      const added = await admin("/config/apps/http/servers/srv0/routes/0", {
        method: "PUT",
        headers: { "content-type": "application/json" },
        body: JSON.stringify(route),
      });
      assert.equal(added.status, 200);
      const event = await firstEvent(name);
      assert.match(event.type, /text\/event-stream/);
      assert.equal(event.data, "data: 1\n\n");
    } finally {
      await admin(`/id/${route["@id"]}`, { method: "DELETE" });
      events.closeAllConnections();
      events.close();
    }
  });

  it("reloads through Caddy, even after another route changes", async () => {
    const client = (await get(one, "/@vite/client")).body;
    const token = client.match(/wsToken = "([^"]*)"/)?.[1] ?? "";
    for (const module of ["/src/main.tsx", "/src/ui/LoginPage.tsx"])
      assert.equal((await get(one, module)).status, 200);

    const socket = new WebSocket(`ws://${one}.localhost:${port}/?token=${token}`, "vite-hmr");
    const messages = [];
    socket.addEventListener("message", (event) => messages.push(JSON.parse(event.data)));
    try {
      await until(() => messages.some((message) => message.type === "connected"), "the socket");
      const added = await admin("/config/apps/http/servers/srv0/routes/0", {
        method: "PUT",
        headers: { "content-type": "application/json" },
        body: JSON.stringify({
          "@id": "passing-by",
          match: [{ host: ["passing.localhost"] }],
          handle: [],
        }),
      });
      assert.equal(added.status, 200);
      await admin("/id/passing-by", { method: "DELETE" });
      await sleep(500);
      assert.equal(socket.readyState, WebSocket.OPEN, "the config reload closed the socket");

      appendFileSync(join(folderOf(one), "web", "src", "ui", "LoginPage.tsx"), "\n// changed\n");
      await until(
        () =>
          messages.some(
            (message) =>
              message.type === "update" &&
              message.updates.some((u) => u.path === "/src/ui/LoginPage.tsx"),
          ),
        "the update",
        10_000,
      );
    } finally {
      socket.close();
    }
  });

  it("is harmless to start twice, and adds a forgotten route again", async () => {
    const first = entryOf(one);
    const routes = await routeIds();
    await succeed(one, "start");
    assert.deepEqual(entryOf(one), first);
    assert.deepEqual(await routeIds(), routes);

    assert.equal((await admin(`/id/redthread-dev-${one}`, { method: "DELETE" })).status, 200);
    await succeed(one, "start");
    assert.deepEqual(entryOf(one), first);
    assert.deepEqual((await routeIds()).toSorted(), routes.toSorted());
    assert.equal(await apiIsUp(one), true);
  });

  it("keeps ports and data when stopped", async () => {
    const first = entryOf(one);
    const pids = pidsOf(one);
    await putObject(first.bucket, "kept/a file (1) + more.txt");
    await succeed(one, "stop");
    await allDead(pids);
    assert.deepEqual(processesIn(folderOf(one)), []);
    assert.equal((await routeIds()).includes(`redthread-dev-${one}`), false);
    assert.equal(await databaseExists(first.database), true);
    assert.equal(await foreignRoute(), foreign);
    assert.match(await succeed(one, "list"), /stopped/);

    await succeed(one, "start");
    assert.deepEqual(entryOf(one).ports, first.ports);
    assert.deepEqual(await listKeys(first.bucket), ["kept/a file (1) + more.txt"]);
  });

  it("removes everything, a full bucket included", async () => {
    const { bucket } = entryOf(one);
    for (const key of ["b & c.txt", "d/é <f>.txt"]) await putObject(bucket, key);
    assert.equal((await listKeys(bucket, 2)).length, 3, "listing is paged");
    const pids = pidsOf(one);
    await succeed(one, "stop", "--remove");
    await assertNothingLeft(one, pids);
    assert.equal(existsSync(join(folderOf(one), ".dev")), false);
    assert.equal(await foreignRoute(), foreign);
    assert.equal(await apiIsUp(two), true);
  });

  const refused = async (message, extra) => {
    const routes = await routeIds().catch(() => null);
    const result = await dev(three, ["start"], extra);
    assert.notEqual(result.code, 0, result.stdout);
    assert.match(result.stderr, message);
    assert.doesNotMatch(result.stdout, /This worktree is at/);
    if (routes) assert.deepEqual(await routeIds(), routes);
    assert.deepEqual(processesIn(folderOf(three)), []);
  };

  it("fails clearly when Caddy isn't running, or has nothing on the port", async () => {
    await refused(/admin API doesn't answer[\s\S]*caddy start --config deploy\/dev\/Caddyfile/, {
      REDTHREAD_CADDY_ADMIN: `http://127.0.0.1:${await freePort()}`,
    });
    await refused(/no HTTP server on port/, { REDTHREAD_DEV_PORT: String(await freePort()) });
    await assertNothingLeft(three);
  });

  it("fails clearly when the name is taken in Caddy", async () => {
    await admin("/config/apps/http/servers/srv0/routes/0", {
      method: "PUT",
      headers: { "content-type": "application/json" },
      body: JSON.stringify({
        "@id": "squatter",
        match: [{ host: [`${three}.localhost`] }],
        handle: [],
      }),
    });
    try {
      await refused(/already taken by another route/);
    } finally {
      await admin("/id/squatter", { method: "DELETE" });
    }
    await assertNothingLeft(three);
  });

  it("fails clearly when the name belongs to another folder", async () => {
    const other = {
      ...entryOf(two),
      name: three,
      ports: { api: 7798, web: 7799 },
      database: databaseName(three),
      bucket: bucketName(three),
      processes: {},
    };
    writeFileSync(entryFile(three), JSON.stringify(other));
    try {
      await refused(/already belongs to/);
      assert.deepEqual(entryOf(three), other);
    } finally {
      rmSync(entryFile(three));
    }
  });

  it("fails clearly when Docker can't be reached", async () => {
    await refused(/Docker isn't running/, { DOCKER_HOST: `unix://${temp}/no-docker.sock` });
    await assertNothingLeft(three);
  });

  it("undoes everything when a late step fails", async () => {
    const config = join(folderOf(three), "web", "vite.config.ts");
    const original = readFileSync(config, "utf8");
    writeFileSync(config, "throw new Error('broken on purpose');\n");
    try {
      await refused(/web server didn't start[\s\S]*broken on purpose/);
      await assertNothingLeft(three);
    } finally {
      writeFileSync(config, original);
    }
  });

  it("undoes everything when interrupted", async () => {
    const script = join(folderOf(three), "scripts", "dev", "dev.mjs");
    const options = { cwd: folderOf(three), env, stdio: "ignore" };
    const child = spawn(process.execPath, [script, "start"], options);
    const closed = new Promise((resolve) => child.on("close", resolve));
    let pids = [];
    while (pids.length === 0 && child.exitCode === null) {
      if (existsSync(entryFile(three))) pids = pidsOf(three);
      await sleep(5);
    }
    child.kill("SIGTERM");
    assert.equal(await closed, 130);
    assert.ok(pids.length > 0);
    await assertNothingLeft(three, pids);
    assert.equal(await foreignRoute(), foreign);
  });

  it("cleans up when the folder is deleted by hand", async () => {
    const pids = pidsOf(two);
    rmSync(folderOf(two), { recursive: true, force: true, maxRetries: 5 });
    writeCacheBack(two);
    await until(() => !existsSync(entryFile(two)), "the watcher", 60_000);
    assert.equal(existsSync(folderOf(two)), false);
    await until(async () => (await inspect(pids.at(-1))) === null, "the watcher to end");
    await allDead(pids);
    assert.equal((await routeIds()).includes(`redthread-dev-${two}`), false);
    assert.equal(await databaseExists(databaseName(two)), false);
    assert.equal(await bucketExists(bucketName(two)), false);
    assert.equal(await foreignRoute(), foreign);
  });

  it("cleans up at the next start when the watcher is dead", async () => {
    git(repo, "worktree", "prune");
    git(repo, "worktree", "add", "-q", folderOf(two), two);
    await succeed(two, "start");
    const pids = pidsOf(two);
    const { watcher } = entryOf(two).processes;
    process.kill(-watcher.pid, "SIGKILL");
    rmSync(folderOf(two), { recursive: true, force: true, maxRetries: 5 });
    writeCacheBack(two);

    assert.match(await succeed(three, "start"), new RegExp(`Cleaned up ${two}`));
    await assertNothingLeft(two, pids);
    assert.equal(existsSync(folderOf(two)), false);

    const last = pidsOf(three);
    await succeed(three, "stop", "--remove");
    await assertNothingLeft(three, last);
    assert.equal(await foreignRoute(), foreign);
    assert.deepEqual(await routeIds(), ["somebody-else", "catch-all"]);
  });
});
