// Fails when the first load is over the budget in docs/frontend.md.
import { readFileSync } from "node:fs";
import path from "node:path";
import { gzipSync } from "node:zlib";

const FIRST_LOAD_LIMIT = 150_000;

const dist = path.resolve(import.meta.dirname, "../dist");
const manifest = JSON.parse(readFileSync(path.join(dist, ".vite/manifest.json"), "utf8"));

const files = new Set();
const seen = new Set();
const visit = (key) => {
  if (seen.has(key)) return;
  seen.add(key);
  const chunk = manifest[key];
  files.add(chunk.file);
  for (const css of chunk.css ?? []) files.add(css);
  for (const imported of chunk.imports ?? []) visit(imported);
};
for (const [key, chunk] of Object.entries(manifest)) if (chunk.isEntry) visit(key);
if (files.size === 0) throw new Error("the build has no entry file");

let total = 0;
for (const file of files) total += gzipSync(readFileSync(path.join(dist, file))).length;

const kB = (bytes) => `${(bytes / 1000).toFixed(1)} kB`;
console.log(`First load: ${kB(total)} gzipped, budget ${kB(FIRST_LOAD_LIMIT)}`);
if (total > FIRST_LOAD_LIMIT) {
  console.error("The first load is over budget. See docs/frontend.md, Performance.");
  process.exit(1);
}
