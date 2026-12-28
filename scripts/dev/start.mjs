import { rmSync } from "node:fs";
import { join } from "node:path";

import { addTestUser, buildBinary, testUser } from "./binary.mjs";
import { addRoute, buildRoute, findForeignHost, removeRoute, requireCaddy } from "./caddy.mjs";
import { address, caddyPort } from "./config.mjs";
import { ensureContainers, grafanaRuns } from "./docker.mjs";
import { DevError, warn } from "./errors.mjs";
import { worktree } from "./git.mjs";
import { environmentLock, withLock } from "./lock.mjs";
import { bucketName, databaseName, routeId } from "./names.mjs";
import { pickPorts } from "./ports.mjs";
import { createDatabase, databaseExists, dropDatabase } from "./postgres.mjs";
import { isOurs, stopGroup } from "./process.mjs";
import { cleanUpGone, isGone, removeEnvironment } from "./remove.mjs";
import { bucketExists, createBucket, deleteBucket } from "./s3.mjs";
import {
  checkThroughCaddy,
  installPackages,
  isHealthy,
  logDir,
  startServers,
  startWatcher,
  stopServers,
  waitForServers,
  writeEnvFile,
} from "./servers.mjs";
import { deleteEntry, listEntries, readEntry, writeEntry } from "./state.mjs";

// Remembers how to undo each step, newest first.
class Undo {
  steps = [];
  aborted = false;

  add(step) {
    this.steps.push(step);
  }

  async run() {
    // One at a time, so a step added while undoing is undone too.
    while (this.steps.length > 0) {
      try {
        await this.steps.pop()();
      } catch (error) {
        warn(`while undoing: ${error.message}`);
      }
    }
  }

  // Once interrupted, the start goes no further.
  async check() {
    if (this.aborted) await new Promise(() => {});
  }
}

async function register(name, root, previous) {
  return withLock("registry", async () => {
    const reserved = new Set(
      listEntries()
        .filter((entry) => entry.name !== name)
        .flatMap((entry) => Object.values(entry.ports)),
    );
    const entry = {
      name,
      path: root,
      ports: await pickPorts({ previous: previous?.ports, reserved }),
      database: databaseName(name),
      bucket: bucketName(name),
      processes: {},
    };
    writeEntry(entry);
    return entry;
  });
}

async function ensureRoute(entry, undo) {
  const route = buildRoute(entry.name, entry.ports);
  // Registered first: the change can be half done when something fails.
  let added = true;
  undo.add(() => added && removeRoute(route["@id"]));
  added = await addRoute(route, caddyPort());
}

async function ensureWatcher(entry, undo) {
  if (await isOurs(entry.processes.watcher)) return;
  entry.processes.watcher = await startWatcher(entry, (record) => {
    undo.add(() => stopGroup(record));
    entry.processes.watcher = record;
  });
  writeEntry(entry);
}

async function startNew(root, name, previous, undo) {
  if (previous) await stopServers(previous);
  await ensureContainers(root);
  await undo.check();

  const entry = await register(name, root, previous);
  undo.add(() => (previous ? writeEntry({ ...previous, processes: {} }) : deleteEntry(name)));

  if (!(await databaseExists(entry.database))) {
    undo.add(() => dropDatabase(entry.database));
    await createDatabase(entry.database);
  }
  if (!(await bucketExists(entry.bucket))) {
    undo.add(() => deleteBucket(entry.bucket));
    await createBucket(entry.bucket);
  }
  await undo.check();

  // Both finish before a failure counts, so nothing is still writing while it is undone.
  const prepared = await Promise.allSettled([installPackages(root), buildBinary(root)]);
  const failed = prepared.find((result) => result.status === "rejected");
  if (failed) throw failed.reason;
  await undo.check();

  undo.add(() => rmSync(join(logDir(root), "env"), { force: true }));
  const settings = writeEnvFile(entry, { telemetry: await grafanaRuns() });
  await addTestUser(entry, settings);
  await undo.check();
  const children = await startServers(entry, settings, (side, record) => {
    if (!entry.processes[side]) undo.add(() => stopGroup(entry.processes[side], root));
    entry.processes[side] = record;
    writeEntry(entry);
  });
  await waitForServers(entry, children);
  await undo.check();

  await ensureRoute(entry, undo);
  await checkThroughCaddy(entry);
  await ensureWatcher(entry, undo);
  await undo.check();
}

async function startLocked(root, name, undo) {
  const servers = await requireCaddy(caddyPort());
  if (findForeignHost(servers, `${name}.localhost`, routeId(name))) {
    throw new DevError(
      `${name}.localhost is already taken by another route in Caddy. Rename this worktree folder.`,
    );
  }
  let entry = readEntry(name);
  if (entry && entry.path !== root) {
    if (!isGone(entry)) {
      throw new DevError(
        `The name "${name}" already belongs to ${entry.path}. Rename this worktree folder.`,
      );
    }
    await removeEnvironment(entry);
    entry = null;
  }
  if (entry && (await isHealthy(entry))) {
    await ensureRoute(entry, undo);
    await checkThroughCaddy(entry);
    await ensureWatcher(entry, undo);
    return;
  }
  await startNew(root, name, entry, undo);
}

export async function start() {
  const { root, name } = await worktree();
  await cleanUpGone();
  await withLock(
    environmentLock(name),
    async () => {
      const undo = new Undo();
      const interrupt = async () => {
        if (undo.aborted) return;
        undo.aborted = true;
        await undo.run();
        process.exit(130);
      };
      const signals = ["SIGINT", "SIGTERM", "SIGHUP"];
      for (const signal of signals) process.on(signal, interrupt);
      try {
        await startLocked(root, name, undo);
      } catch (error) {
        // An interrupt already undoes everything, and ends the process when it has.
        await undo.check();
        await undo.run();
        throw error;
      } finally {
        await undo.check();
        for (const signal of signals) process.off(signal, interrupt);
      }
    },
    { timeout: 600_000 },
  );
  process.stdout.write(`Log in as ${testUser(name)}, with DEV_PASSWORD from .dev/env.\n`);
  process.stdout.write(`This worktree is at ${address(name)}\n`);
}
