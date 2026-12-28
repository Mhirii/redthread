import { join } from "node:path";

import { grafana, postgres, s3 } from "./config.mjs";
import { DevError } from "./errors.mjs";
import { exec, lastLines } from "./exec.mjs";
import { withLock } from "./lock.mjs";

const compose = (root) => ["compose", "-f", join(root, "deploy", "dev", "compose.yaml")];

async function healthy(container) {
  const format = "{{.State.Health.Status}}";
  const result = await exec("docker", ["inspect", "--format", format, container]);
  return result.code === 0 && result.stdout.trim() === "healthy";
}

export async function requireDocker() {
  const result = await exec("docker", ["version", "--format", "{{.Server.Version}}"], {
    timeout: 20_000,
  });
  if (result.code !== 0) {
    throw new DevError(
      `Docker isn't running or can't be reached. Start Docker and try again.\n${lastLines(result.stderr, 2)}`,
    );
  }
}

// Postgres alone is enough for the Rust tests.
export async function ensurePostgres(root) {
  await ensure(root, [postgres.container], ["postgres"]);
}

export async function ensureContainers(root) {
  await ensure(root, [postgres.container, s3.container]);
}

async function ensure(root, containers, services = []) {
  await requireDocker();
  await withLock(
    "containers",
    async () => {
      const states = await Promise.all(containers.map((name) => healthy(name)));
      if (!states.includes(false)) return;
      const result = await exec(
        "docker",
        [...compose(root), "up", "--detach", "--wait", "--wait-timeout", "120", ...services],
        { timeout: 600_000 },
      );
      if (result.code !== 0) {
        throw new DevError(`The shared containers didn't start.\n${lastLines(result.stderr, 8)}`);
      }
    },
    { timeout: 600_000 },
  );
}

export const grafanaRuns = () => healthy(grafana.container);

export async function startGrafana(root) {
  await requireDocker();
  const up = ["up", "--detach", "--wait", "--wait-timeout", "300", "grafana"];
  const result = await exec("docker", [...compose(root), ...up], { timeout: 900_000 });
  if (result.code !== 0) {
    throw new DevError(`Grafana didn't start.\n${lastLines(result.stderr, 8)}`);
  }
}

export async function stopGrafana(root) {
  await requireDocker();
  const remove = ["rm", "--stop", "--force", "--volumes", "grafana"];
  const result = await exec("docker", [...compose(root), "--profile", "grafana", ...remove]);
  if (result.code !== 0) {
    throw new DevError(`Grafana didn't stop.\n${lastLines(result.stderr, 8)}`);
  }
}
