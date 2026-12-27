import { rmSync } from "node:fs";

import { ensureContainers } from "./docker.mjs";
import { worktree } from "./git.mjs";
import { environmentLock, withLock } from "./lock.mjs";
import { deleteData, takeDown } from "./remove.mjs";
import { logDir } from "./servers.mjs";
import { listEntries, readEntry } from "./state.mjs";

export async function stop({ remove = false } = {}) {
  const { root, name: derived } = await worktree();
  // By path first: it is what says which environment is this folder's.
  const name = listEntries().find((entry) => entry.path === root)?.name ?? derived;
  await withLock(environmentLock(name), async () => {
    const entry = readEntry(name);
    if (entry?.path !== root) {
      process.stdout.write("This worktree has no environment.\n");
      return;
    }
    await takeDown(entry);
    if (!remove) {
      process.stdout.write(`Stopped ${name}. Its data and ports are kept.\n`);
      return;
    }
    await ensureContainers(root);
    await deleteData(entry);
    rmSync(logDir(root), { recursive: true, force: true });
    process.stdout.write(`Removed ${name}.\n`);
  });
}
