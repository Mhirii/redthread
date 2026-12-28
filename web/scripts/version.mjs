// The version in Cargo.toml, so that the About page and `redthread --version` say the same.
import { readFileSync } from "node:fs";
import path from "node:path";

const cargo = readFileSync(path.resolve(import.meta.dirname, "../../Cargo.toml"), "utf8");
const found = /^version = "([^"]+)"$/m.exec(cargo);
if (!found) throw new Error("Cargo.toml has no version");

export const version = found[1];
