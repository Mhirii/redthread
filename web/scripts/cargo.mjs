// Runs cargo from the scripts of the front end.
import { execFile } from "node:child_process";
import { homedir } from "node:os";
import path from "node:path";
import { promisify } from "node:util";

const root = path.resolve(import.meta.dirname, "../..");

/** What `cargo` prints for a line such as `tree --locked`. */
export async function cargo(line) {
  // The same places as in the justfile. A build started by an editor knows neither.
  const places = [
    process.env.PATH,
    "/opt/homebrew/opt/rustup/bin",
    path.join(homedir(), ".cargo/bin"),
  ];
  const { stdout } = await promisify(execFile)("cargo", line.split(" "), {
    cwd: root,
    env: { ...process.env, PATH: places.join(path.delimiter) },
    maxBuffer: 64 * 1024 * 1024,
  });
  return stdout;
}
