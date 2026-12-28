// Prints what a first visit loads. There is no limit, see docs/frontend.md, Performance.
import { readdirSync, readFileSync, statSync } from "node:fs";
import path from "node:path";
import { gzipSync } from "node:zlib";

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

const first = new Set();
for (const [key, chunk] of Object.entries(manifest)) if (chunk.isEntry) visit(key, first);
if (first.size === 0) throw new Error("the build has no entry file");

// The first piece shows the loading screen and loads the app. Each page is a chunk of its own on
// top, and the heaviest one counts.
const loadedBy = (chunks) => [...chunks].flatMap((key) => manifest[key].dynamicImports ?? []);
const app = new Set(first);
for (const key of loadedBy(first)) visit(key, app);
const isBoard = (page) => page.includes("routes/demo.");
const pages = loadedBy(app).filter((page) => !isBoard(page));
const heaviest = (some) => Math.max(...some.map((page) => size(visit(page, new Set(app)))));

const assets = path.join(dist, "assets");
const typefaces = readdirSync(assets).filter((name) => name.endsWith(".woff2"));
const weight = typefaces.reduce((sum, name) => sum + statSync(path.join(assets, name)).size, 0);

const kB = (bytes) => `${(bytes / 1000).toFixed(1)} kB`;
console.log(`Size until the loading screen can show: ${kB(size(first))} gzipped`);
console.log(
  `Size of the first load, with the heaviest page but the board: ${kB(heaviest(pages))} gzipped`,
);
console.log(
  `Size of the first load, with the board: ${kB(heaviest(loadedBy(app).filter(isBoard)))} gzipped`,
);
// Compressed already. A browser gets the ones a page uses.
console.log(`Size of the typefaces: ${kB(weight)}`);
