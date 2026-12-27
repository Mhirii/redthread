import { join } from "node:path";

import { postgres, s3 } from "./config.mjs";
import { DevError } from "./errors.mjs";
import { exec, lastLines } from "./exec.mjs";
import { withLock } from "./lock.mjs";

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
      const file = join(root, "deploy", "dev", "compose.yaml");
      const result = await exec(
        "docker",
        ["compose", "-f", file, "up", "--detach", "--wait", "--wait-timeout", "120", ...services],
        { timeout: 600_000 },
      );
      if (result.code !== 0) {
        throw new DevError(`The shared containers didn't start.\n${lastLines(result.stderr, 8)}`);
      }
    },
    { timeout: 600_000 },
  );
}
