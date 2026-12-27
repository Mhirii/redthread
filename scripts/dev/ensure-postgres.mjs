// Starts the shared development Postgres when it isn't running. The Rust tests need it.
import path from "node:path";

import { ensurePostgres } from "./docker.mjs";
import { DevError } from "./errors.mjs";

try {
  await ensurePostgres(path.resolve(import.meta.dirname, "..", ".."));
} catch (error) {
  if (!(error instanceof DevError)) throw error;
  console.error(error.message);
  process.exit(1);
}
