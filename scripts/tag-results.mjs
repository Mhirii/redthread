// The release results that `just release` writes in a tag message and the tag workflow requires.
import { execFileSync } from "node:child_process";

const HEADING = "Release results";
export const MANUAL = [
  { name: "fps targets on an old laptop", optional: false },
  { name: "Safari on a Mac", optional: true },
];

/** `checks` holds the names that passed, `manual` maps each manual check to its answer. */
export function message(version, commit, checks, manual) {
  const lines = [
    ...checks.map((name) => `- ${name}: passed`),
    ...MANUAL.map(({ name }) => `- ${name}: ${manual[name]}`),
  ];
  return `Redthread ${version}\n\n${HEADING} for ${commit}\n\n${lines.join("\n")}\n`;
}

/** What is wrong with a tag message, or null. */
export function problem(text, commit) {
  const tied = new RegExp(`^${HEADING} for ([0-9a-f]{40})$`, "m").exec(text)?.[1];
  if (!tied) return "the tag has no release results. Create it with `just release`";
  if (tied !== commit) return `the release results are for ${tied}, but the tag is on ${commit}`;
  const results = [...text.matchAll(/^- (.+): (.+)$/gm)].map(([, name, result]) => ({
    name,
    result,
  }));
  for (const { name, optional } of MANUAL) {
    const result = results.find((entry) => entry.name === name)?.result;
    if (result !== "passed" && !(optional && result === "not available"))
      return `"${name}" didn't pass`;
  }
  const automatic = results.filter(({ name }) => !MANUAL.some((manual) => manual.name === name));
  if (automatic.length === 0) return "the release results list no automatic check";
  const failed = automatic.find(({ result }) => result !== "passed");
  return failed ? `"${failed.name}" didn't pass` : null;
}

if (import.meta.main) {
  const tag = process.argv[2];
  const git = (...args) => execFileSync("git", args, { encoding: "utf8" }).trim();
  const kind = git("cat-file", "-t", `refs/tags/${tag}`);
  const text = kind === "tag" ? git("tag", "-l", "--format=%(contents)", tag) : "";
  const wrong = problem(text, git("rev-parse", `refs/tags/${tag}^{commit}`));
  if (wrong) {
    console.error(`Tag ${tag} refused: ${wrong}.`);
    process.exit(1);
  }
  console.log(`Tag ${tag} has its release results.`);
}
