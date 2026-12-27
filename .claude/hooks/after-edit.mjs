// PostToolUse: formats and lints the changed file, and runs clippy on the changed crate.
import { spawnSync } from "node:child_process";
import { existsSync, readFileSync, realpathSync } from "node:fs";
import path from "node:path";

const input = JSON.parse(readFileSync(0, "utf8"));
const root = realpathSync(path.resolve(import.meta.dirname, "../.."));
const named = path.resolve(input.cwd ?? root, input.tool_input.file_path ?? "");
if (!existsSync(named)) process.exit(0);
const file = realpathSync(named);
const relative = path.relative(root, file);
if (relative.startsWith("..") || /(^|\/)(node_modules|dist|target|generated)\//.test(relative)) {
  process.exit(0);
}

const problems = [];
function run(command, args) {
  const { error, status, stdout, stderr } = spawnSync(command, args, {
    cwd: root,
    encoding: "utf8",
  });
  if (error) problems.push(`${command} can't run: ${error.message}`);
  else if (status !== 0) problems.push(`${stdout}${stderr}`.trim());
}

function crateOf(from) {
  for (let folder = path.dirname(from); folder !== root; folder = path.dirname(folder)) {
    const manifest = path.join(folder, "Cargo.toml");
    if (existsSync(manifest)) return /^name = "(.+)"/m.exec(readFileSync(manifest, "utf8"))?.[1];
  }
  return undefined;
}

if (file.endsWith(".rs")) {
  run("rustfmt", ["--edition", "2024", file]);
  const crate = crateOf(file);
  if (crate) {
    const strict = ["--quiet", "--all-targets", "--", "-D", "warnings"];
    run("cargo", ["clippy", "--package", crate, ...strict]);
  }
} else if (/\.([cm]?[jt]s|tsx|css|json|html)$/.test(file)) {
  const web = relative.startsWith("web/");
  const bin = path.join(root, "web/node_modules/.bin");
  if (existsSync(bin) && (web || /^(scripts|\.claude\/hooks)\//.test(relative))) {
    run(`${bin}/oxfmt`, ["-c", "web/.oxfmtrc.json", "--no-error-on-unmatched-pattern", file]);
    if (/[jt]sx?$/.test(file)) {
      run(`${bin}/oxlint`, [
        "-c",
        `${web ? "web" : "scripts"}/.oxlintrc.json`,
        "--deny-warnings",
        file,
      ]);
    }
  }
}

if (problems.length > 0) {
  console.error(problems.join("\n\n"));
  process.exit(2);
}
