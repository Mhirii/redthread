// Machine-wide locks in the state folder.
//
// A lock is a folder of numbered files, and the highest number is the holder.
// Taking over from a dead owner means creating the next number, which only one
// process can do, so nobody ever deletes a lock someone else may have taken.
import { randomUUID } from "node:crypto";
import {
  linkSync,
  mkdirSync,
  readdirSync,
  readFileSync,
  renameSync,
  rmSync,
  writeFileSync,
} from "node:fs";
import { join } from "node:path";
import { setTimeout as sleep } from "node:timers/promises";

import { stateDir } from "./config.mjs";
import { DevError } from "./errors.mjs";
import { inspect } from "./process.mjs";

const generations = (folder) =>
  readdirSync(folder)
    .filter((file) => /^\d+$/.test(file))
    .map(Number)
    .toSorted((a, b) => b - a);

async function isHeld(file) {
  let owner;
  try {
    owner = JSON.parse(readFileSync(file, "utf8"));
  } catch {
    // Removed by a newer holder while we were looking.
    return true;
  }
  if (owner.released) return false;
  return (await inspect(owner.pid))?.start === owner.start;
}

async function tryAcquire(folder, owner) {
  const [top = 0] = generations(folder);
  if (top > 0 && (await isHeld(join(folder, String(top))))) return null;
  const mine = top + 1;
  const file = join(folder, String(mine));
  const draft = join(folder, `draft-${randomUUID()}`);
  writeFileSync(draft, JSON.stringify(owner));
  try {
    linkSync(draft, file);
  } catch (error) {
    if (error.code === "EEXIST") return null;
    throw error;
  } finally {
    rmSync(draft, { force: true });
  }
  if (generations(folder)[0] !== mine) {
    rmSync(file, { force: true });
    return null;
  }
  for (const old of generations(folder)) {
    if (old < mine) rmSync(join(folder, String(old)), { force: true });
  }
  return file;
}

export async function acquire(name, { timeout = 180_000 } = {}) {
  const folder = join(stateDir(), "locks", name);
  mkdirSync(folder, { recursive: true });
  const owner = { pid: process.pid, start: (await inspect(process.pid))?.start };
  const deadline = Date.now() + timeout;
  for (;;) {
    const file = await tryAcquire(folder, owner);
    if (file) {
      return () => {
        const draft = join(folder, `draft-${randomUUID()}`);
        writeFileSync(draft, JSON.stringify({ released: true }));
        renameSync(draft, file);
      };
    }
    if (Date.now() > deadline) {
      throw new DevError(`Another command still holds the "${name}" lock in ${folder}.`);
    }
    await sleep(50 + Math.random() * 100);
  }
}

export async function withLock(name, work, options) {
  const release = await acquire(name, options);
  try {
    return await work();
  } finally {
    release();
  }
}

export const environmentLock = (name) => `env-${name}`;
