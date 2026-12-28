// The licences file against what the package managers say ships.
import assert from "node:assert/strict";
import { execFileSync } from "node:child_process";
import { mkdirSync, mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import path from "node:path";
import { after, before, test } from "node:test";

import { cargo } from "../web/scripts/cargo.mjs";
import { shipped, textsOf, write } from "../web/scripts/notices.mjs";

const web = path.resolve(import.meta.dirname, "../web");

/** `name version` of every crate and npm package that ships. */
async function expected() {
  const tree = await cargo(
    "tree --locked -p redthread -e normal,no-proc-macro --target x86_64-unknown-linux-gnu " +
      "--prefix none --format {p}",
  );
  const names = new Set();
  for (const line of tree.split("\n")) {
    const [, name, version] = /^(\S+) v(\S+)/.exec(line) ?? [];
    if (name && !name.startsWith("redthread")) names.add(`${name} ${version}`);
  }
  const crates = names.size;
  const list = ["list", "--prod", "--depth", "Infinity", "--json"];
  const visit = (dependencies = {}) => {
    for (const [name, one] of Object.entries(dependencies)) {
      names.add(`${one.from ?? name} ${one.version}`);
      visit(one.dependencies);
    }
  };
  for (const project of JSON.parse(execFileSync("pnpm", list, { cwd: web }))) {
    visit(project.dependencies);
  }
  assert.ok(crates > 100 && names.size > crates + 20, "both lists have packages");
  return [...names];
}

/** The names in the file that have a text under them. */
function named(file) {
  const found = new Set();
  for (const block of file.split(/^={80}\n/m).slice(1)) {
    const [titles, text] = block.split(/^-{80}\n/m);
    if (!text?.trim()) continue;
    for (const title of titles.trim().split("\n")) found.add(title.replace(/ \(.*\)$/, ""));
  }
  return found;
}

const missing = (names, file) => {
  const found = named(file);
  return names.filter((name) => !found.has(name));
};

let folder;
let packages;
before(async () => {
  folder = mkdtempSync(path.join(tmpdir(), "redthread-licences-"));
  packages = await shipped();
});
after(() => rmSync(folder, { recursive: true, force: true }));

test("every package that ships is in the file, with a text", async () => {
  const names = await expected();
  assert.deepEqual(missing(names, write(packages)), []);

  const [first] = names;
  const is = ({ name, version }) => `${name} ${version}` === first;
  const gone = packages.filter((one) => !is(one));
  assert.deepEqual(missing(names, write(gone)), [first]);
  const empty = packages.map((one) => (is(one) ? { ...one, texts: [""] } : one));
  assert.deepEqual(missing(names, write(empty)), [first]);
});

test("what is only for testing isn't in it, and what ships from a tool is", () => {
  const names = new Set(packages.map(({ name }) => name));
  for (const tool of ["proptest", "vitest", "vite"]) assert.ok(!names.has(tool), tool);
  for (const part of ["tailwindcss", "BodoniModa", "Geist"]) assert.ok(names.has(part), part);
});

test("a package without a licence file gets the standard text, or stops the build", () => {
  const one = { name: "bare", version: "1.0.0", authors: ["Ada"], folder };
  const [text] = textsOf({ ...one, licence: "Rare-1.0 OR MIT" });
  assert.match(text, /^Copyright \(c\) Ada\n\nPermission is hereby granted/);
  assert.throws(() => textsOf({ ...one, licence: "Rare-1.0" }), /bare 1\.0\.0 .* Rare-1\.0/);
  assert.throws(() => textsOf({ ...one, licence: "MIT AND Rare-1.0" }), /bare 1\.0\.0/);
});

test("licences of code inside a package count too, and notices", () => {
  const files = {
    LICENSE: "own",
    NOTICE: "notice",
    "inner/LICENSE": "inner",
    "inner/COPYING": "no",
  };
  const one = path.join(folder, "full");
  mkdirSync(path.join(one, "inner"), { recursive: true });
  for (const [name, text] of Object.entries(files)) writeFileSync(path.join(one, name), text);
  assert.deepEqual(textsOf({ name: "full", version: "1", authors: [], folder: one }), [
    "own",
    "notice",
    "inner",
  ]);
});
