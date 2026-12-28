// The local Grafana, one for all worktrees.
import { grafana } from "./config.mjs";
import { startGrafana, stopGrafana } from "./docker.mjs";
import { worktree } from "./git.mjs";

export async function runGrafana({ stop }) {
  const { root } = await worktree();
  if (stop) {
    await stopGrafana(root);
    process.stdout.write("Stopped Grafana. What it held is gone.\n");
    return;
  }
  await startGrafana(root);
  process.stdout.write(`Grafana is at ${grafana.page}\n`);
  process.stdout.write(
    "A running environment keeps its settings. To send to Grafana, run: just dev-stop && just dev\n",
  );
}
