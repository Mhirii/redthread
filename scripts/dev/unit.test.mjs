// Quick tests: no Docker, no Caddy.
import assert from "node:assert/strict";
import { execFileSync, spawn } from "node:child_process";
import {
  existsSync,
  mkdirSync,
  mkdtempSync,
  readFileSync,
  readdirSync,
  rmSync,
  writeFileSync,
} from "node:fs";
import { createServer as createHttpServer } from "node:http";
import { createServer } from "node:net";
import { tmpdir } from "node:os";
import { basename, join } from "node:path";
import { after, before, describe, it } from "node:test";

import {
  addRoute,
  buildRoute,
  findForeignHost,
  listensOn,
  nextChange,
  removeRoute,
  serversOn,
  staysPlainHttp,
} from "./caddy.mjs";
import { worktree } from "./git.mjs";
import { acquire, withLock } from "./lock.mjs";
import { bucketName, databaseName, environmentName, maxNameLength } from "./names.mjs";
import { isFree, pickPorts } from "./ports.mjs";
import { inspect, isOurs, startDetached, stopGroup } from "./process.mjs";
import { removeLeftovers } from "./remove.mjs";
import { writeEnvFile } from "./servers.mjs";

let folder;
before(() => {
  folder = mkdtempSync(join(tmpdir(), "redthread-dev-unit-"));
  process.env.REDTHREAD_DEV_STATE = folder;
});
after(() => rmSync(folder, { recursive: true, force: true }));

describe("names", () => {
  it("reduces a folder name to letters, digits and dashes", () => {
    assert.equal(environmentName("Feat board_threads"), "feat-board-threads");
    assert.equal(environmentName("  --Été  2!"), "ete-2");
  });

  it("refuses a name that reduces to nothing", () => {
    assert.throws(() => environmentName("__ !"), /no letters or digits/);
  });

  it("cuts long names and keeps them apart", () => {
    const [a, b] = [environmentName(`${"x".repeat(80)}a`), environmentName(`${"x".repeat(80)}b`)];
    assert.notEqual(a, b);
    for (const name of [a, b, environmentName(`${"y".repeat(39)}-${"z".repeat(30)}`)]) {
      assert.ok(name.length <= maxNameLength);
      assert.ok(databaseName(name).length <= 63);
      assert.ok(bucketName(name).length <= 63);
      assert.match(name, /^[a-z0-9]+(-[a-z0-9]+)*$/);
    }
    assert.equal(environmentName("x".repeat(maxNameLength)), "x".repeat(maxNameLength));
  });

  it("calls the main checkout redthread, and a worktree by its folder", async () => {
    const main = join(folder, "Some Checkout");
    const env = Object.fromEntries(
      Object.entries(process.env).filter(([key]) => !key.startsWith("GIT_")),
    );
    const git = (...args) =>
      execFileSync(
        "git",
        [
          "-c",
          "user.name=t",
          "-c",
          "user.email=t@example.invalid",
          "-c",
          "commit.gpgsign=false",
          "-c",
          "core.hooksPath=/dev/null",
          ...args,
        ],
        { cwd: main, env, stdio: "pipe" },
      );
    mkdirSync(join(main, "deep"), { recursive: true });
    git("init", "-q", "-b", "main");
    git("commit", "-q", "--allow-empty", "-m", "start");
    git("worktree", "add", "-q", "-b", "other", join(folder, "My_Feature"));
    assert.equal((await worktree(join(main, "deep"))).name, "redthread");
    const linked = await worktree(join(folder, "My_Feature"));
    assert.equal(linked.name, "my-feature");
    assert.equal(basename(linked.root), "My_Feature");
  });
});

describe("settings", () => {
  it("name Grafana only while it runs", () => {
    const entry = { name: "mine", path: folder, ports: { api: 7700, web: 7701 } };
    const written = (telemetry) => {
      writeEnvFile(entry, { telemetry });
      const lines = readFileSync(join(folder, ".dev", "env"), "utf8").split("\n");
      return lines.filter((line) => line.startsWith("OTEL_"));
    };
    assert.deepEqual(written(false), []);
    const [endpoint, attributes] = written(true);
    assert.equal(endpoint, "OTEL_EXPORTER_OTLP_ENDPOINT=http://127.0.0.1:17704");
    const start =
      /^OTEL_RESOURCE_ATTRIBUTES=service\.namespace=mine,service\.instance\.id=[\da-f-]{36}$/;
    assert.match(attributes, start);
    assert.notEqual(written(true)[1], attributes);
  });
});

describe("ports", () => {
  const all = async () => true;

  it("takes the first two free ones", async () => {
    const free = async (port) => port !== 7701;
    assert.deepEqual(await pickPorts({ reserved: new Set([7700]), free }), {
      api: 7702,
      web: 7703,
    });
  });

  it("keeps the previous ones when still free", async () => {
    const previous = { api: 7750, web: 7700 };
    assert.deepEqual(await pickPorts({ previous, free: all }), previous);
    assert.deepEqual(await pickPorts({ previous, reserved: new Set([7750]), free: all }), {
      api: 7701,
      web: 7700,
    });
  });

  it("says when none is left", async () => {
    await assert.rejects(
      pickPorts({ free: all, range: { first: 7700, last: 7700 } }),
      /No free port/,
    );
  });

  for (const host of ["127.0.0.1", "::1", "0.0.0.0", "::"]) {
    it(`sees a listener on ${host}`, async () => {
      const server = createServer();
      await new Promise((resolve) =>
        server.listen({ port: 0, host, ipv6Only: host.includes(":") }, resolve),
      );
      const { port } = server.address();
      assert.equal(await isFree(port), false);
      await new Promise((resolve) => server.close(resolve));
      assert.equal(await isFree(port), true);
    });
  }
});

describe("processes", () => {
  it("only stops the process it started", async () => {
    const { record } = await startDetached({
      command: process.execPath,
      args: ["-e", "setInterval(() => {}, 1000)", "marker-one"],
      cwd: folder,
      log: join(folder, "child.log"),
      marker: "marker-one",
    });
    assert.ok(await isOurs(record));
    // A reused pid shows another start time or another command.
    await stopGroup({ ...record, start: "Thu Jan  1 00:00:00 1970" });
    await stopGroup({ ...record, marker: "something else" });
    assert.ok(await inspect(record.pid));
    await stopGroup(record);
    assert.equal(await isOurs(record), false);
  });
});

describe("locks", () => {
  it("lets one holder in at a time", async () => {
    let inside = 0;
    let most = 0;
    await Promise.all(
      Array.from({ length: 8 }, () =>
        withLock("one", async () => {
          most = Math.max(most, ++inside);
          await new Promise((resolve) => setTimeout(resolve, 10));
          inside--;
        }),
      ),
    );
    assert.equal(most, 1);
    assert.equal(readdirSync(join(folder, "locks", "one")).length, 1);
  });

  it("times out while the owner is alive", async () => {
    const release = await acquire("held");
    await assert.rejects(acquire("held", { timeout: 200 }), /still holds/);
    release();
  });

  it("takes over from a dead owner, or a reused pid", async () => {
    for (const [name, owner] of [
      ["dead", { pid: 999_999, start: "x" }],
      ["reused", { pid: process.pid, start: "x" }],
    ]) {
      mkdirSync(join(folder, "locks", name), { recursive: true });
      writeFileSync(join(folder, "locks", name, "1"), JSON.stringify(owner));
      (await acquire(name, { timeout: 2_000 }))();
    }
  });

  it("gives a dead owner's lock to one process at a time", async () => {
    mkdirSync(join(folder, "locks", "race"), { recursive: true });
    writeFileSync(join(folder, "locks", "race", "1"), JSON.stringify({ pid: 999_999, start: "x" }));
    const marker = join(folder, "inside");
    const code = `
      import { rmSync, writeFileSync } from "node:fs";
      import { withLock } from ${JSON.stringify(new URL("./lock.mjs", import.meta.url).href)};
      await withLock("race", async () => {
        writeFileSync(${JSON.stringify(marker)}, "", { flag: "wx" });
        await new Promise((resolve) => setTimeout(resolve, 30));
        rmSync(${JSON.stringify(marker)});
      });`;
    const codes = await Promise.all(
      Array.from({ length: 6 }, () => {
        const child = spawn(process.execPath, ["--input-type=module", "-e", code], {
          stdio: "inherit",
        });
        return new Promise((resolve) => child.on("close", resolve));
      }),
    );
    assert.deepEqual(codes, [0, 0, 0, 0, 0, 0]);
  });
});

describe("caddy config", () => {
  const route = buildRoute("demo", { api: 7700, web: 7701 });
  const catchAll = { handle: [{ handler: "static_response" }] };

  it("knows which servers listen on a port", () => {
    for (const listen of [
      ":8888",
      "localhost:8888",
      "[::1]:8888",
      "tcp/127.0.0.1:8888",
      ":8000-9000",
    ]) {
      assert.ok(listensOn({ listen: [listen] }, 8888), listen);
    }
    assert.equal(listensOn({ listen: [":18888", ":888"] }, 8888), false);
    assert.deepEqual(serversOn({ a: { listen: [":80"] }, b: { listen: [":8888"] } }, 8888), ["b"]);
  });

  it("only accepts a server that stays plain HTTP with a host route", () => {
    assert.ok(staysPlainHttp({ automatic_https: { disable: true } }, 8888));
    assert.ok(staysPlainHttp({}, 8888, 8888));
    assert.equal(staysPlainHttp({}, 8888), false);
    assert.equal(staysPlainHttp({ automatic_https: { skip: ["a.localhost"] } }, 8888), false);
    const tls = { automatic_https: { disable: true }, tls_connection_policies: [{}] };
    assert.equal(staysPlainHttp(tls, 8888), false);
  });

  it("finds a name used by someone else, however deep", () => {
    const theirs = { match: [{ host: ["Demo.localhost"] }] };
    const nested = { handle: [{ handler: "subroute", routes: [theirs] }] };
    assert.ok(findForeignHost({ a: { routes: [nested] } }, "demo.localhost", route["@id"]));
    assert.equal(
      findForeignHost({ a: { routes: [route, catchAll] } }, "demo.localhost", route["@id"]),
      false,
    );
  });

  it("inserts first, replaces what changed and never duplicates", () => {
    assert.deepEqual(nextChange(undefined, route), {
      method: "PUT",
      path: "/routes",
      body: [route],
    });
    assert.deepEqual(nextChange([catchAll], route), {
      method: "PUT",
      path: "/routes/0",
      body: route,
    });
    assert.equal(nextChange([route, catchAll], structuredClone(route)), null);
    assert.equal(nextChange([catchAll, route], route).path, "/routes/1");
    assert.equal(nextChange([buildRoute("demo", { api: 1, web: 2 })], route).method, "DELETE");
    assert.equal(nextChange([route, route], route).path, "/routes/1");
  });

  describe("against an admin API that changes under our feet", () => {
    const servers = { srv0: { listen: [":8888"], routes: [catchAll] } };
    let version = 0;
    let conflicts = 0;
    let admin;

    before(async () => {
      admin = createHttpServer((request, response) => {
        const chunks = [];
        request.on("data", (chunk) => chunks.push(chunk));
        request.on("end", () => {
          if (request.method === "GET") {
            response.writeHead(200, { etag: `"${version}"` });
            return response.end(JSON.stringify(servers));
          }
          // Somebody else gets in first, a few times.
          if (conflicts < 3 || request.headers["if-match"] !== `"${version}"`) {
            conflicts++;
            version++;
            response.writeHead(412);
            return response.end();
          }
          const index = Number(request.url.split("/").at(-1));
          if (request.method === "DELETE") servers.srv0.routes.splice(index, 1);
          else servers.srv0.routes.splice(index, 0, JSON.parse(Buffer.concat(chunks)));
          version++;
          response.end();
        });
      });
      await new Promise((resolve) => admin.listen(0, "127.0.0.1", resolve));
      process.env.REDTHREAD_CADDY_ADMIN = `http://127.0.0.1:${admin.address().port}`;
    });
    after(() => {
      delete process.env.REDTHREAD_CADDY_ADMIN;
      admin.close();
    });

    it("retries, adds once and removes only ours", async () => {
      assert.equal(await addRoute(route, 8888), true);
      assert.equal(await addRoute(route, 8888), false);
      assert.deepEqual(servers.srv0.routes, [route, catchAll]);
      assert.equal(await removeRoute(route["@id"]), true);
      assert.deepEqual(servers.srv0.routes, [catchAll]);
    });
  });
});

describe("leftovers of a deleted worktree", () => {
  const deleted = (name) => {
    const path = join(folder, name);
    mkdirSync(join(path, "web", "node_modules", ".vite"), { recursive: true });
    return path;
  };

  it("removes the front end cache and the folders it leaves empty", () => {
    const path = deleted("gone");
    removeLeftovers(path);
    assert.equal(existsSync(path), false);
    removeLeftovers(path);
  });

  it("keeps every other file", () => {
    const path = deleted("kept");
    writeFileSync(join(path, "notes.txt"), "mine");
    removeLeftovers(path);
    assert.deepEqual(readdirSync(path), ["notes.txt"]);
  });
});
