// PreToolUse: asks Ahmed before a protected file changes, and refuses to skip the git hooks.
import { existsSync, readFileSync, realpathSync } from "node:fs";
import path from "node:path";

import { isExpected, isSetting, reason } from "../../scripts/protected.mjs";
import { commands } from "./shell.mjs";

const input = JSON.parse(readFileSync(0, "utf8"));
const root = realpathSync(path.resolve(import.meta.dirname, "../.."));

function decide(permissionDecision, permissionDecisionReason) {
  const hookSpecificOutput = {
    hookEventName: "PreToolUse",
    permissionDecision,
    permissionDecisionReason,
  };
  console.log(JSON.stringify({ hookSpecificOutput }));
  process.exit(0);
}

/** Path inside the repo, or null. Follows links, so a link can't hide a protected file. */
function inRepo(file, from) {
  let folder = path.resolve(from, file);
  const rest = [];
  while (!existsSync(folder)) {
    rest.unshift(path.basename(folder));
    folder = path.dirname(folder);
  }
  const relative = path.relative(root, path.join(realpathSync(folder), ...rest));
  return relative.startsWith("..") || path.isAbsolute(relative) ? null : relative;
}

function checkEdit({ file_path: file, content, old_string: from, new_string: to, replace_all }) {
  const relative = inRepo(file, input.cwd ?? root);
  if (relative === null) return;
  const before = existsSync(file) ? readFileSync(file, "utf8") : null;
  const after =
    content ??
    (replace_all
      ? (before ?? "").replaceAll(from, () => to)
      : (before ?? "").replace(from, () => to));
  const why = reason(relative, before, after);
  if (why) decide("ask", `${relative} is protected: ${why}. Only Ahmed can allow this change.`);
}

const WRITERS =
  /^(cp|dd|install|ln|mv|patch|perl|python[\d.]*|node|rm|ruby|rsync|tee|truncate|unlink)$/;

function writtenFiles({ words, redirects }) {
  const [name, ...rest] = words;
  const inPlace =
    /^g?sed$/.test(name) && rest.some((word) => /^(-[a-zA-Z]*i|--in-place)/.test(word));
  const git =
    name === "git" &&
    /^(checkout|restore|rm|mv|apply)$/.test(rest.find((w) => !w.startsWith("-")) ?? "");
  return WRITERS.test(name) || inPlace || git ? [...redirects, ...rest] : redirects;
}

function checkCommand(text) {
  for (const command of commands(text)) {
    const { words, variables } = command;
    const [name, ...rest] = words;
    if (name === "git") {
      const commit = rest.includes("commit") && rest.some((word) => /^-[a-z]*n[a-z]*$/.test(word));
      const skips = rest.includes("--no-verify") || commit;
      if (skips || rest.some((word) => /core\.hookspath/i.test(word))) {
        decide("deny", "Git hooks are never skipped or redirected. Fix what they report instead.");
      }
    }
    const line = words.join(" ");
    const accepts =
      /\binsta\b.*(\baccept\b|\breview\b|--accept)/.test(line) ||
      /\bvitest\b.*(\s-u\b|--update)/.test(line) ||
      variables.some((variable) => /^INSTA_(UPDATE|FORCE)/.test(variable));
    if (accepts) decide("ask", "This changes snapshots. Only Ahmed can allow it.");

    for (const word of writtenFiles(command)) {
      // Also looks inside a word, for paths in inline scripts.
      for (const part of [word, ...word.split(/[\s'"`(),;=]+/)]) {
        const relative = part && !part.includes("\0") ? inRepo(part, input.cwd ?? root) : null;
        if (
          relative &&
          (isSetting(relative) || (isExpected(relative) && existsSync(path.join(root, relative))))
        ) {
          decide(
            "ask",
            `This command may change ${relative}, which is protected. Only Ahmed can allow it.`,
          );
        }
      }
    }
  }
}

if (input.tool_name === "Bash") checkCommand(input.tool_input.command ?? "");
else checkEdit(input.tool_input);
