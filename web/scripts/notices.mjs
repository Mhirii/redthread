// The licence of every package that ships in Redthread, Rust and npm, as one text file. Gives
// `virtual:licences`, its address. It is made when something asks for it, as in physics.mjs.
import { execFile } from "node:child_process";
import {
  globSync,
  mkdirSync,
  readdirSync,
  readFileSync,
  realpathSync,
  statSync,
  writeFileSync,
} from "node:fs";
import path from "node:path";
import { promisify } from "node:util";

import { cargo } from "./cargo.mjs";

const NAME = "virtual:licences";
const web = path.resolve(import.meta.dirname, "..");
const LINUX = "x86_64-unknown-linux-gnu";
// Development packages of which a part ships.
const PARTLY = ["tailwindcss"];

const LICENCE = /^(licen[cs]e|copying|unlicense)|licen[cs]e(\.(txt|md))?$/i;
const NOTICE = /^(notice|copyright|authors)/i;
// The code of others inside a package. Only this name: what else lies there may be a licence that
// was not chosen, such as the GPL beside zstd's own.
const INSIDE = "**/LICEN[CS]E*";
const CODE = /\.(rs|c|cc|cpp|h|go|js|mjs|ts|json|toml|py|sh|html)$/i;

const bySpelling = (a, b) => (a < b ? -1 : Number(a > b));

/** The crates in the binary on Linux, without ours. Macros run while building, and don't ship. */
export async function crates() {
  const [tree, metadata] = await Promise.all([
    cargo(
      `tree --locked --package redthread --target ${LINUX} ` +
        "--edges normal,no-proc-macro --prefix none --format {p}",
    ),
    cargo("metadata --locked --format-version 1"),
  ]);
  const known = new Map(
    JSON.parse(metadata).packages.map((one) => [`${one.name} v${one.version}`, one]),
  );
  const names = new Set(tree.split("\n").flatMap((line) => /^\S+ v\S+/.exec(line)?.[0] ?? []));
  return [...names]
    .map((name) => known.get(name))
    .filter(({ source }) => source !== null)
    .map(({ name, version, license, authors, manifest_path: manifest }) => ({
      name,
      version,
      licence: license,
      authors: authors.map((author) => author.replace(/\s*<.*>$/, "")),
      folder: path.dirname(manifest),
    }));
}

function npmPackage(folder) {
  const about = JSON.parse(readFileSync(path.join(folder, "package.json"), "utf8"));
  const author = about.author?.name ?? about.author?.replace(/\s*[<(].*$/, "");
  return {
    name: about.name,
    version: about.version,
    licence: about.license,
    authors: author ? [author] : [],
    folder,
  };
}

/** The npm packages that the front end is made of. */
async function npmPackages() {
  const list = ["licenses", "list", "--prod", "--json"];
  const { stdout } = await promisify(execFile)("pnpm", list, { cwd: web });
  const folders = Object.values(JSON.parse(stdout))
    .flat()
    .flatMap(({ paths }) => paths);
  if (folders.length === 0) throw new Error("pnpm listed no packages");
  const partly = PARTLY.map((name) => realpathSync(path.join(web, "node_modules", name)));
  return [...folders, ...partly].map((folder) => npmPackage(folder));
}

/** Each typeface has its licence next to it. */
function typefaces() {
  const folder = path.join(web, "src/theme/fonts");
  return readdirSync(folder).flatMap((file) => {
    const name = /^(.+)-LICENSE\.txt$/.exec(file)?.[1];
    if (!name) return [];
    const text = read(path.join(folder, file));
    const licence = text.includes("Apache License") ? "Apache-2.0" : "OFL-1.1";
    return { name, version: "", licence, texts: [text] };
  });
}

const read = (file) => readFileSync(file, "utf8").replaceAll("\r\n", "\n").trim();

/** The standard text of the first licence we have one for, from the folder `standard`. */
function standardText({ name, version, licence, authors }, standard) {
  const choices = (licence ?? "").replaceAll(/[()]/g, "").split(/ OR |\//);
  for (const choice of choices) {
    try {
      const texts = choice.split(" AND ").map((one) => read(path.join(standard, `${one}.txt`)));
      const holders = authors.length > 0 ? authors.join(", ") : `the authors of ${name}`;
      return [`Copyright (c) ${holders}`, ...texts].join("\n\n");
    } catch (error) {
      if (error.code !== "ENOENT") throw error;
    }
  }
  throw new Error(
    `${name} ${version} has no licence file, and there is no standard text for ${licence}. ` +
      `Add it to web/scripts/licences/`,
  );
}

/** The licence and notice files of a package, or the standard text when it has no licence. */
export function textsOf(one, standard = path.join(import.meta.dirname, "licences")) {
  const own = readdirSync(one.folder, { withFileTypes: true })
    .filter((entry) => entry.isFile() && !CODE.test(entry.name))
    .map(({ name }) => name)
    .toSorted(bySpelling);
  const licences = own.filter((name) => LICENCE.test(name));
  const inside = globSync(INSIDE, { cwd: one.folder, exclude: ["**/node_modules"] })
    .filter((name) => !CODE.test(name) && statSync(path.join(one.folder, name)).isFile())
    .toSorted(bySpelling);
  const files = new Set([...licences, ...own.filter((name) => NOTICE.test(name)), ...inside]);
  const texts = [...files].map((name) => read(path.join(one.folder, name))).filter(Boolean);
  return licences.length > 0 ? texts : [standardText(one, standard), ...texts];
}

const RULE = "=".repeat(80);
const LINE = "-".repeat(80);

/** One block for each text, under the packages it belongs to. Many share theirs. */
export function write(packages) {
  const owners = new Map();
  for (const { name, version, licence, texts } of packages) {
    const title = [name, version, `(${licence})`].filter(Boolean).join(" ");
    for (const text of texts) {
      owners.set(text, (owners.get(text) ?? new Set()).add(title));
    }
  }
  return [...owners]
    .map(([text, titles]) => ({ text, titles: [...titles].toSorted(bySpelling).join("\n") }))
    .toSorted((a, b) => bySpelling(a.titles, b.titles) || bySpelling(a.text, b.text))
    .map(({ text, titles }) => `${RULE}\n${titles}\n${LINE}\n\n${text}\n`)
    .join("\n");
}

/** Everything that ships, with its texts. */
export async function shipped() {
  const [rust, npm] = await Promise.all([crates(), npmPackages()]);
  const packages = [...rust, ...npm].map((one) => Object.assign(one, { texts: textsOf(one) }));
  return [...packages, ...typefaces()];
}

async function build() {
  // Vite only serves what is inside its own folder.
  const file = path.join(web, "node_modules/.licences/licences.txt");
  const text = write(await shipped());
  mkdirSync(path.dirname(file), { recursive: true });
  writeFileSync(file, text);
  return file;
}

/** @returns {import("vite").Plugin} */
export const licences = () => ({
  name: "redthread-licences",
  resolveId: (id) => (id === NAME ? `\0${NAME}` : undefined),
  load: async (id) => {
    if (id !== `\0${NAME}`) return undefined;
    return `export { default } from ${JSON.stringify(`${await build()}?url&no-inline`)};`;
  },
});
