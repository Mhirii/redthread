// Per-worktree development environments. See docs/development.md.
import { DevError } from "./errors.mjs";
import { runGrafana } from "./grafana.mjs";
import { list } from "./list.mjs";
import { start } from "./start.mjs";
import { stop } from "./stop.mjs";

const usage =
  "Usage: node scripts/dev/dev.mjs start | stop [--remove] | list [--json] | grafana [--stop]";

const commands = {
  start: { flags: [], run: () => start() },
  stop: { flags: ["--remove"], run: (flags) => stop({ remove: flags.includes("--remove") }) },
  list: { flags: ["--json"], run: (flags) => list({ json: flags.includes("--json") }) },
  grafana: { flags: ["--stop"], run: (flags) => runGrafana({ stop: flags.includes("--stop") }) },
};

const [name, ...flags] = process.argv.slice(2);
const command = Object.hasOwn(commands, name ?? "") ? commands[name] : null;

if (!command || flags.some((flag) => !command.flags.includes(flag))) {
  process.stderr.write(`${usage}\n`);
  process.exitCode = 2;
} else {
  try {
    await command.run(flags);
  } catch (error) {
    process.stderr.write(`${error instanceof DevError ? error.message : error.stack}\n`);
    process.exitCode = 1;
  }
}
