import { spawn } from "node:child_process";
import { closeSync, openSync } from "node:fs";
import { setTimeout as sleep } from "node:timers/promises";

import { exec } from "./exec.mjs";

async function ps(args) {
  const result = await exec("ps", args, { env: { ...process.env, LC_ALL: "C", TZ: "UTC" } });
  return result.code === 0 ? result.stdout.trim() : "";
}

// The start time and command line of a live process, or null. Pids get reused,
// so a pid alone says nothing.
export async function inspect(pid) {
  const [state, start, command] = await Promise.all(
    ["stat=", "lstart=", "command="].map((field) => ps(["-ww", "-o", field, "-p", String(pid)])),
  );
  if (!start || !command || state.startsWith("Z")) return null;
  return { start, command };
}

export async function isOurs(record) {
  if (!record?.pid) return false;
  const found = await inspect(record.pid);
  return found !== null && found.start === record.start && found.command.includes(record.marker);
}

// Starts a detached process in its own group, logging to a file.
export async function startDetached({ command, args, cwd, log, marker, env, onSpawn }) {
  const out = openSync(log, "w");
  let child;
  try {
    child = spawn(command, args, { cwd, env, detached: true, stdio: ["ignore", out, out] });
  } finally {
    closeSync(out);
  }
  await new Promise((resolve, reject) => {
    child.once("spawn", resolve);
    child.once("error", reject);
  });
  child.unref();
  const record = { pid: child.pid, start: null, marker };
  // Known before anything else can fail, so it can always be stopped.
  onSpawn?.(record, child);
  record.start = (await inspect(child.pid))?.start ?? null;
  return { record, child };
}

function signal(target, name) {
  try {
    process.kill(target, name);
    return true;
  } catch {
    return false;
  }
}

// Members of a group whose leader is gone, limited to those we can recognise.
async function orphans(pgid, folder) {
  const lines = (await ps(["-A", "-ww", "-o", "pid=,pgid=,command="])).split("\n");
  return lines.some((line) => {
    const [, group, command] = line.trim().match(/^\d+\s+(\d+)\s+(.*)$/) ?? [];
    return Number(group) === pgid && folder !== undefined && command.includes(folder);
  });
}

// Stops the whole process group, only if it is still the one we started.
export async function stopGroup(record, folder) {
  if (!record?.pid || record.pid === process.pid) return;
  const found = await inspect(record.pid);
  if (found) {
    if (found.start !== record.start || !found.command.includes(record.marker)) return;
  } else if (!(await orphans(record.pid, folder))) {
    return;
  }
  if (!signal(-record.pid, "SIGTERM")) return;
  for (let waited = 0; waited < 5_000; waited += 100) {
    if (!signal(-record.pid, 0)) return;
    await sleep(100);
  }
  signal(-record.pid, "SIGKILL");
}
