// Files that Claude Code may only change with permission, and that CI lists on the pull request.
// See the rules in docs/quality.md.

/** Any change needs permission, a new file included. */
const SETTINGS = [
  /^\.github\//,
  /^\.githooks\//,
  /^\.claude\/(settings\.json$|hooks\/)/,
  /^(justfile|clippy\.toml|deny\.toml|\.gitleaks\.toml|rust-toolchain\.toml)$/,
  /(^|\/)(clippy|rustfmt|\.rustfmt|nextest)\.toml$/,
  /(^|\/)(\.oxlintrc|\.oxfmtrc|tsconfig[^/]*)\.json$/,
  /(^|\/)(oxlint|oxfmt|vitest|playwright)\.config\.[cm]?[jt]s$/,
  /^web\/scripts\//,
  /^scripts\/[^/]+$/,
];

/** Expected results. Adding one is normal work, changing one is not. */
const EXPECTED = [/\.snap$/, /(^|\/)__snapshots__\//, /(^|\/)expected\//];

/** Files with protected parts: the lint sections of a manifest, and the scripts of the web package. */
const PARTS = [
  { file: /(^|\/)Cargo\.toml$/, part: lintSections },
  { file: /(^|\/)package\.json$/, part: packageScripts },
];

function lintSections(text) {
  const sections = text.split(/^(?=\[)/m).filter((section) => /^\[[^\]]*lints/.test(section));
  return sections.map((section) => section.trim()).join("\n");
}

function packageScripts(text) {
  try {
    return JSON.stringify(JSON.parse(text).scripts ?? {});
  } catch {
    return text;
  }
}

const matches = (list, file) => list.some((pattern) => pattern.test(file));

export const isSetting = (file) => matches(SETTINGS, file);
export const isExpected = (file) => matches(EXPECTED, file);

/**
 * Why changing `file` (relative to the repo) needs permission, or null.
 * `before` and `after` are the contents, with null for a file that doesn't exist.
 */
export function reason(file, before, after) {
  if (isSetting(file)) return "it holds check, lint, hook or CI settings";
  if (isExpected(file) && before !== null) return "it holds expected results";
  for (const { file: pattern, part } of PARTS) {
    if (pattern.test(file) && part(before ?? "") !== part(after ?? "") && before !== null) {
      return "the change touches its lint settings or check scripts";
    }
  }
  return null;
}
