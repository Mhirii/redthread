// Writes a Brotli and a gzip copy beside each file the server sends, so that it never compresses
// while someone waits.
import { readdirSync, readFileSync, writeFileSync } from "node:fs";
import path from "node:path";
import { brotliCompressSync, gzipSync } from "node:zlib";

const dist = path.resolve(import.meta.dirname, "../dist");
// Typefaces are compressed already.
const assets = readdirSync(path.join(dist, "assets"))
  .filter((name) => !name.endsWith(".woff2"))
  .map((name) => path.join("assets", name));

for (const name of ["index.html", ...assets]) {
  const file = path.join(dist, name);
  const content = readFileSync(file);
  writeFileSync(`${file}.br`, brotliCompressSync(content));
  writeFileSync(`${file}.gz`, gzipSync(content, { level: 9 }));
}
