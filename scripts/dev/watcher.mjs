// Waits for a worktree folder to disappear, then removes its environment.
// Every import is static: the files may be gone when they are needed.
import { setTimeout as sleep } from "node:timers/promises";

import { environmentLock, withLock } from "./lock.mjs";
import { isGone, removeEnvironment } from "./remove.mjs";
import { readEntry } from "./state.mjs";

const [name, path] = process.argv.slice(2);

const stillMine = (entry) =>
  entry?.path === path && (entry.processes?.watcher?.pid ?? process.pid) === process.pid;

for (let wait = 2_000; stillMine(readEntry(name));) {
  await sleep(wait);
  const entry = readEntry(name);
  if (!stillMine(entry) || !isGone(entry)) continue;
  try {
    await withLock(environmentLock(name), async () => {
      const current = readEntry(name);
      if (stillMine(current) && isGone(current)) await removeEnvironment(current);
    });
    break;
  } catch (error) {
    console.error(`${new Date().toISOString()} ${error.message}`);
    // Taking the environment down clears the pids, ours included.
    wait = 10_000;
  }
}
