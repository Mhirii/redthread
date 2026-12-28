// Gives `virtual:physics`, the address of the WASM file. It is built when something asks for it, so
// that the dev server, the builds and nothing else need the Rust compiler.
import { execFile } from "node:child_process";
import { copyFileSync, mkdirSync } from "node:fs";
import { homedir } from "node:os";
import path from "node:path";
import { promisify } from "node:util";

const NAME = "virtual:physics";
const root = path.resolve(import.meta.dirname, "../..");
const TARGET = "wasm32-unknown-unknown";

async function build() {
  // The same places as in the justfile. A build started by an editor knows neither.
  const places = [
    process.env.PATH,
    "/opt/homebrew/opt/rustup/bin",
    path.join(homedir(), ".cargo/bin"),
  ];
  const { stdout } = await promisify(execFile)(
    "cargo",
    [
      ["rustc", "--package", "redthread-physics", "--locked", "--lib"],
      ["--crate-type", "cdylib", "--target", TARGET, "--profile", "wasm"],
      ["--message-format", "json-render-diagnostics"],
    ].flat(),
    { cwd: root, env: { ...process.env, PATH: places.join(path.delimiter) } },
  );
  const built = stdout
    .split("\n")
    .filter((line) => line.startsWith("{"))
    .flatMap((line) => JSON.parse(line).filenames ?? [])
    .findLast((name) => name.endsWith(".wasm"));
  // Vite only serves what is inside its own folder.
  const file = path.join(root, "web/node_modules/.physics/physics.wasm");
  mkdirSync(path.dirname(file), { recursive: true });
  copyFileSync(built, file);
  return file;
}

/** @returns {import("vite").Plugin} */
export const physics = () => ({
  name: "redthread-physics",
  resolveId: (id) => (id === NAME ? `\0${NAME}` : undefined),
  load: async (id) => {
    if (id !== `\0${NAME}`) return undefined;
    // Never written into the script: the content policy has no `data:`.
    return `export { default } from ${JSON.stringify(`${await build()}?url&no-inline`)};`;
  },
});
