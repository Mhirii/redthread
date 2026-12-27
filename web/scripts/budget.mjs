// Fails when the first load or the typefaces are over the budget in docs/frontend.md.
import { readdirSync, readFileSync, statSync } from "node:fs";
import path from "node:path";
import { gzipSync } from "node:zlib";

const FIRST_LOAD_LIMIT = 150_000;
const TYPEFACES_LIMIT = 55_000;

const dist = path.resolve(import.meta.dirname, "../dist");
const manifest = JSON.parse(readFileSync(path.join(dist, ".vite/manifest.json"), "utf8"));

const visit = (key, chunks) => {
  if (chunks.has(key)) return chunks;
  chunks.add(key);
  for (const imported of manifest[key].imports ?? []) visit(imported, chunks);
  return chunks;
};
const size = (chunks) => {
  const files = new Set();
  for (const key of chunks) {
    files.add(manifest[key].file);
    for (const css of manifest[key].css ?? []) files.add(css);
  }
  let bytes = 0;
  for (const file of files) bytes += gzipSync(readFileSync(path.join(dist, file))).length;
  return bytes;
};

const entry = new Set();
for (const [key, chunk] of Object.entries(manifest)) if (chunk.isEntry) visit(key, entry);
if (entry.size === 0) throw new Error("the build has no entry file");

// Each page is a chunk of its own, loaded on top of the entry. The heaviest one counts.
const pages = [...entry].flatMap((key) => manifest[key].dynamicImports ?? []);
const total = Math.max(size(entry), ...pages.map((page) => size(visit(page, new Set(entry)))));

const kB = (bytes) => `${(bytes / 1000).toFixed(1)} kB`;
console.log(`First load: ${kB(total)} gzipped, budget ${kB(FIRST_LOAD_LIMIT)}`);
if (total > FIRST_LOAD_LIMIT) {
  console.error("The first load is over budget. See docs/frontend.md, Performance.");
  process.exit(1);
}

// They are compressed already, and the first load above leaves them out. A browser gets the ones
// a page uses.
const assets = path.join(dist, "assets");
const typefaces = readdirSync(assets).filter((name) => name.endsWith(".woff2"));
if (typefaces.length === 0) throw new Error("the build has no typefaces");
const weight = typefaces.reduce((sum, name) => sum + statSync(path.join(assets, name)).size, 0);
console.log(`Typefaces: ${kB(weight)}, budget ${kB(TYPEFACES_LIMIT)}`);
if (weight > TYPEFACES_LIMIT) {
  console.error("The typefaces are over budget. See docs/frontend.md, Performance.");
  process.exit(1);
}
