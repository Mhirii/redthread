// Every lint exception carries a reason: `// oxlint-disable-next-line rule -- why`.
// Oxlint has no rule for this. For Rust, clippy checks it.
import { globSync, readFileSync } from "node:fs";
import path from "node:path";

const root = path.resolve(import.meta.dirname, "../..");
const files = globSync(["web/**/*.{ts,tsx,js,mjs}", "{scripts,.claude/hooks}/**/*.mjs"], {
  cwd: root,
  exclude: (name) => /(^|\/)(node_modules|dist|generated)$/.test(name),
});

const missing = [];
for (const file of files) {
  const lines = readFileSync(path.join(root, file), "utf8").split("\n");
  for (const [index, line] of lines.entries()) {
    const exception = /(?:\/\/|\/\*)\s*(?:ox|es)lint-disable(.*)/.exec(line);
    if (exception && !/\s--\s+\S{3,}/.test(exception[1])) missing.push(`${file}:${index + 1}`);
  }
}
if (missing.length > 0) {
  console.error(`Lint exceptions without a reason (add "-- why"):\n  ${missing.join("\n  ")}`);
  process.exit(1);
}
