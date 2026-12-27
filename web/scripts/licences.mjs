// Fails on any npm licence outside the allowed list. deny.toml does the same for Rust.
import { execFileSync } from "node:child_process";

const SHIPPED = [
  "0BSD",
  "Apache-2.0",
  "BSD-2-Clause",
  "BSD-3-Clause",
  "CC0-1.0",
  "ISC",
  "MIT",
  "Unlicense",
];
// Build tools that never reach the product.
const TOOLS = [...SHIPPED, "BlueOak-1.0.0", "CC-BY-4.0", "MPL-2.0"];

const allowed = (expression, list) => {
  const parts = expression.replace(/^\(|\)$/g, "").split(" OR ");
  return parts.some((part) => part.split(" AND ").every((licence) => list.includes(licence)));
};

const check = (flag, list) => {
  const json = execFileSync("pnpm", ["licenses", "list", "--json", flag], {
    cwd: `${import.meta.dirname}/..`,
    encoding: "utf8",
  });
  const byLicence = Object.entries(JSON.parse(json));
  if (byLicence.length === 0) throw new Error(`pnpm listed no packages for ${flag}`);
  return byLicence
    .filter(([licence]) => !allowed(licence, list))
    .flatMap(([licence, packages]) => packages.map(({ name }) => `${name}: ${licence}`));
};

const refused = [...check("--prod", SHIPPED), ...check("--dev", TOOLS)];
if (refused.length > 0) {
  console.error(`Licences outside the allowed list:\n  ${refused.join("\n  ")}`);
  process.exit(1);
}
console.log("All npm licences are allowed");
