// The two servers of a worktree and its watcher.
import { randomBytes, randomUUID } from "node:crypto";
import { mkdirSync, readFileSync, statSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { setTimeout as sleep } from "node:timers/promises";
import { fileURLToPath } from "node:url";

import { binaryPath, testUser } from "./binary.mjs";
import { address, caddyPort, grafana, postgres, s3, stateDir, testPassword } from "./config.mjs";
import { DevError } from "./errors.mjs";
import { exec, lastLines, logTail } from "./exec.mjs";
import { httpRequest } from "./http.mjs";
import { isOurs, startDetached, stopGroup } from "./process.mjs";
import { writeAtomic } from "./state.mjs";

const script = (file) => fileURLToPath(new URL(file, import.meta.url));

export const logDir = (root) => join(root, ".dev");

const modified = (path) => {
  try {
    return statSync(path).mtimeMs;
  } catch {
    return 0;
  }
};

export async function installPackages(root) {
  const web = join(root, "web");
  const stamp = join(web, "node_modules", ".redthread-installed");
  const installed = Math.max(modified(stamp), modified(join(web, "node_modules", ".modules.yaml")));
  if (installed > 0 && installed >= modified(join(web, "pnpm-lock.yaml"))) return;
  process.stdout.write("Installing front end packages.\n");
  const result = await exec("pnpm", ["install", "--frozen-lockfile"], {
    cwd: web,
    env: { ...process.env, CI: "true" },
    timeout: 600_000,
  });
  if (result.code !== 0) {
    throw new DevError(
      `pnpm install failed in web/.\n${lastLines(result.stdout + result.stderr, 8)}`,
    );
  }
  writeFileSync(stamp, "");
}

// Writes the server's settings and returns them. With telemetry, the server sends to Grafana.
export function writeEnvFile(entry, { telemetry }) {
  const lines = {
    DATABASE_URL: `postgres://${postgres.user}:${postgres.password}@${postgres.host}:${postgres.port}/${entry.database}`,
    S3_ENDPOINT: s3.endpoint,
    S3_REGION: s3.region,
    S3_BUCKET: entry.bucket,
    S3_ACCESS_KEY_ID: s3.accessKey,
    S3_SECRET_ACCESS_KEY: s3.secretKey,
    S3_PATH_STYLE: "true",
    API_PORT: entry.ports.api,
    WEB_PORT: entry.ports.web,
    PUBLIC_URL: address(entry.name),
    // New at each start, so no worktree accepts another one's tokens.
    JWT_KEY: randomBytes(32).toString("hex"),
    // Caddy
    TRUSTED_PROXIES: "127.0.0.1,::1",
    DEV_USER: testUser(entry.name),
    DEV_PASSWORD: testPassword,
    ...(telemetry && {
      OTEL_EXPORTER_OTLP_ENDPOINT: grafana.endpoint,
      // A new instance at each start, or the counters would seem to go on from the last one.
      OTEL_RESOURCE_ATTRIBUTES: `service.namespace=${entry.name},service.instance.id=${randomUUID()}`,
    }),
  };
  const text = Object.entries(lines)
    .map(([key, value]) => `${key}=${value}\n`)
    .join("");
  mkdirSync(logDir(entry.path), { recursive: true });
  writeAtomic(join(logDir(entry.path), "env"), text, { mode: 0o600 });
  return lines;
}

// Starts both servers. onSpawn sees each one as soon as it exists.
export async function startServers(entry, settings, onSpawn) {
  const { path: root, ports } = entry;
  const api = await startDetached({
    command: binaryPath(root),
    args: ["all"],
    cwd: root,
    log: join(logDir(root), "api.log"),
    marker: `${binaryPath(root)} all`,
    // Only its own settings, or it could send telemetry wherever this shell does.
    env: settings,
    onSpawn: (record) => onSpawn("api", record),
  });
  onSpawn("api", api.record);
  const web = await startDetached({
    command: join(root, "web", "node_modules", ".bin", "vite"),
    args: ["--host", "127.0.0.1", "--port", String(ports.web), "--strictPort"],
    cwd: join(root, "web"),
    log: join(logDir(root), "web.log"),
    marker: `--port ${ports.web}`,
    env: { ...process.env, NO_COLOR: "1" },
    onSpawn: (record) => onSpawn("web", record),
  });
  onSpawn("web", web.record);
  return { api: api.child, web: web.child };
}

async function status(url, headers) {
  try {
    return await httpRequest(url, { headers, timeout: 10_000 });
  } catch {
    return null;
  }
}

const answers = async (url, expected, headers) => (await status(url, headers))?.status === expected;
const apiAnswers = (entry) => answers(`http://127.0.0.1:${entry.ports.api}/readyz`, 200);
const webAnswers = (entry) => answers(`http://127.0.0.1:${entry.ports.web}/`, 200);

async function until(check, failed, timeout) {
  const deadline = Date.now() + timeout;
  while (!(await check())) {
    const reason = failed();
    if (reason || Date.now() > deadline) return reason || "no answer in time";
    await sleep(150);
  }
  return null;
}

export async function waitForServers(entry, children) {
  const checks = {
    api: () => apiAnswers(entry),
    web: () => webAnswers(entry),
  };
  for (const [side, check] of Object.entries(checks)) {
    const child = children[side];
    const exited = () =>
      child.exitCode === null && child.signalCode === null ? null : "it stopped";
    const problem = await until(check, exited, 90_000);
    if (problem) {
      const log = join(logDir(entry.path), `${side}.log`);
      throw new DevError(
        `The ${side} server didn't start: ${problem}. See ${log}\n${logTail(readFileSync(log, "utf8"))}`,
      );
    }
  }
}

const through = (entry) => ({ host: `${entry.name}.localhost:${caddyPort()}` });

export async function checkThroughCaddy(entry) {
  const base = `http://127.0.0.1:${caddyPort()}`;
  const check = async () =>
    // Vite answers 200 to any path, so only a refusal proves that this is the server.
    (await answers(`${base}/api/me`, 401, through(entry))) &&
    (await answers(`${base}/`, 200, through(entry)));
  if (await until(check, () => null, 15_000)) {
    throw new DevError(`${address(entry.name)} doesn't answer through Caddy.`);
  }
}

export async function isRunning(entry) {
  return (await isOurs(entry.processes?.api)) && (await isOurs(entry.processes?.web));
}

export async function isHealthy(entry) {
  return (await isRunning(entry)) && (await apiAnswers(entry)) && (await webAnswers(entry));
}

export async function startWatcher(entry, onSpawn) {
  const folder = join(stateDir(), "logs");
  mkdirSync(folder, { recursive: true });
  const { record } = await startDetached({
    command: process.execPath,
    args: [script("./watcher.mjs"), entry.name, entry.path],
    // Neither the folder nor the log may be inside the worktree.
    cwd: folder,
    log: join(folder, `${entry.name}.watcher.log`),
    marker: `watcher.mjs ${entry.name} `,
    onSpawn,
  });
  return record;
}

export async function stopServers(entry) {
  for (const record of Object.values(entry.processes ?? {})) {
    await stopGroup(record, entry.path);
  }
}
