// The registry: one JSON file per environment.
import { mkdirSync, readdirSync, readFileSync, renameSync, rmSync, writeFileSync } from "node:fs";
import { join } from "node:path";

import { stateDir } from "./config.mjs";
import { warn } from "./errors.mjs";

const folder = () => join(stateDir(), "envs");
const fileOf = (name) => join(folder(), `${name}.json`);

export function writeAtomic(file, content, options) {
  const draft = `${file}.${process.pid}.tmp`;
  writeFileSync(draft, content, options);
  renameSync(draft, file);
}

export function readEntry(name) {
  try {
    return JSON.parse(readFileSync(fileOf(name), "utf8"));
  } catch (error) {
    if (error.code !== "ENOENT") warn(`can't read ${fileOf(name)}: ${error.message}`);
    return null;
  }
}

export function writeEntry(entry) {
  mkdirSync(folder(), { recursive: true });
  writeAtomic(fileOf(entry.name), `${JSON.stringify(entry, null, 2)}\n`);
}

export function deleteEntry(name) {
  rmSync(fileOf(name), { force: true });
}

export function listEntries() {
  let files;
  try {
    files = readdirSync(folder());
  } catch (error) {
    if (error.code === "ENOENT") return [];
    throw error;
  }
  return files
    .filter((file) => file.endsWith(".json"))
    .toSorted()
    .map((file) => readEntry(file.slice(0, -".json".length)))
    .filter(Boolean);
}
