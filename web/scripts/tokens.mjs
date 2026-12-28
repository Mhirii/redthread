// Refuses a look that isn't a token: hex and other written colours, arbitrary sizes, and Tailwind's
// own colours and times. Oxlint has no rule for this. Only src/theme/ may hold values.
import { globSync, readFileSync } from "node:fs";
import path from "node:path";

const PALETTE =
  "slate|gray|zinc|neutral|stone|red|orange|amber|yellow|lime|green|emerald|teal|cyan|sky|blue|indigo|violet|purple|fuchsia|pink|rose|taupe|mauve|mist|olive";

const RULES = [
  ["a hex colour", /(?<![\w&/])#(?:[0-9a-f]{3,4}|[0-9a-f]{6}|[0-9a-f]{8})\b/gi],
  ["a written colour", /\b(?:rgba?|hsla?|hwb|lab|lch|oklab|oklch|color-mix)\(/gi],
  // `data-[side=top]:` and `[&>svg]:` are conditions, not values.
  [
    "an arbitrary value",
    /(?<=[\s"'`:!-])(?:[a-z][\w-]*-\[[^\]\s"'`]+\]|\[[a-z-]+:[^\]\s"'`]+\])(?=[\s"'`/!]|$)/gm,
  ],
  ["a written size", /(?<![\w.-])\d*\.?\d+(?:px|rem|em|pt|ch|v[hw]|dv[hw])\b/g],
  [
    "a colour by its name",
    /(?<=color: ?|fill=|stroke=)["'](?:white|black|[a-z]*(?:red|blue|green|gray|grey|yellow|orange|purple|pink|brown))["']/gi,
  ],
  ["a time of Tailwind's own", /\b(?:(?:duration|delay)-\d+|animate-[a-z]+)\b/g],
  // Without one of our times it takes Tailwind's.
  [
    "a transition without a time",
    /(?:\btransition-[a-z]+\b|(?<=["'`][^"'`]*)(?<![\w-])transition(?=[ "'`])(?=[^"'`]*["'`]))(?!.*\bduration-\()/g,
  ],
  [
    "a colour of Tailwind's own",
    new RegExp(`\\b[a-z-]+-(?:(?:${PALETTE})-\\d{2,3}|white|black)\\b`, "g"),
  ],
];

/** What is wrong in a source file, one line each. */
export function untokened(source) {
  const problems = [];
  for (const [index, line] of source.split("\n").entries()) {
    for (const [what, rule] of RULES) {
      for (const [found] of line.matchAll(rule)) problems.push(`${index + 1}: ${what}, ${found}`);
    }
  }
  return problems;
}

if (process.argv[1] === import.meta.filename) {
  const root = path.resolve(import.meta.dirname, "..");
  const files = globSync("src/**/*.{ts,tsx,css}", {
    cwd: root,
    exclude: (name) => ["src/generated", "src/theme"].includes(name),
  });
  const problems = files.flatMap((file) =>
    untokened(readFileSync(path.join(root, file), "utf8")).map((problem) => `${file}:${problem}`),
  );
  if (problems.length > 0) {
    console.error(`Use a token from src/theme/ instead:\n  ${problems.join("\n  ")}`);
    process.exit(1);
  }
}
