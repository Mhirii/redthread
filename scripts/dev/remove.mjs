// Taking an environment down. Everything here is loaded up front, so the
// watcher can still run it after the worktree's files are gone.
import { existsSync, rmdirSync, rmSync } from "node:fs";
import { join } from "node:path";

import { CaddyDown, removeRoute } from "./caddy.mjs";
import { requireDocker } from "./docker.mjs";
import { warn } from "./errors.mjs";
import { environmentLock, withLock } from "./lock.mjs";
import { routeId } from "./names.mjs";
import { dropDatabase } from "./postgres.mjs";
import { deleteBucket } from "./s3.mjs";
import { stopServers } from "./servers.mjs";
import { deleteEntry, listEntries, readEntry, writeEntry } from "./state.mjs";

export const isGone = (entry) => !existsSync(join(entry.path, ".git"));

// Stops servers and watcher and removes the route. Data and ports stay.
export async function takeDown(entry) {
  await stopServers(entry);
  try {
    await removeRoute(routeId(entry.name));
  } catch (error) {
    // A Caddy that isn't running has no route of ours to keep.
    if (!(error instanceof CaddyDown)) throw error;
    warn(error.message);
  }
  writeEntry({ ...entry, processes: {} });
}

export async function deleteData(entry) {
  await requireDocker();
  await dropDatabase(entry.database);
  await deleteBucket(entry.bucket);
  deleteEntry(entry.name);
}

// Vite can write its cache back while its folder is being deleted, straight into web/ once
// package.json is gone, and the router's plugin its temporary files. Only those go, and the
// folders they leave empty: any other file may be someone's work.
export function removeLeftovers(folder) {
  for (const generated of ["node_modules", ".vite", ".tanstack"]) {
    rmSync(join(folder, "web", generated), { recursive: true, force: true });
  }
  for (const empty of [join(folder, "web"), folder]) {
    try {
      rmdirSync(empty);
    } catch (error) {
      if (error.code === "ENOTEMPTY" || error.code === "EEXIST") return;
      if (error.code !== "ENOENT") throw error;
    }
  }
}

export async function removeEnvironment(entry) {
  await takeDown(entry);
  if (isGone(entry)) removeLeftovers(entry.path);
  await deleteData(entry);
}

// Cleans up after worktrees whose folder was deleted by hand. A failure is
// reported and tried again next time.
export async function cleanUpGone() {
  for (const { name } of listEntries().filter(isGone)) {
    try {
      await withLock(environmentLock(name), async () => {
        const entry = readEntry(name);
        if (!entry || !isGone(entry)) return;
        await removeEnvironment(entry);
        process.stdout.write(`Cleaned up ${name}, its folder is gone.\n`);
      });
    } catch (error) {
      warn(`couldn't clean up ${name}: ${error.message}`);
    }
  }
}
