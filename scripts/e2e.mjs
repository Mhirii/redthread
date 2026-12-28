// The browser tests, against the real binary with the built front end inside it: a release build
// run from a folder of its own, on a free port, with a throwaway database and bucket on the shared Postgres and S3.
// Arguments go to Playwright. Install its browser once with:
// `pnpm --dir web exec playwright install chromium`
import { spawn } from "node:child_process";
import { randomBytes } from "node:crypto";
import { copyFileSync, mkdtempSync, openSync, readFileSync, rmSync } from "node:fs";
import { createServer } from "node:net";
import { tmpdir } from "node:os";
import path from "node:path";
import { setTimeout as sleep } from "node:timers/promises";

import { postgres, s3 } from "./dev/config.mjs";
import { ensureContainers } from "./dev/docker.mjs";
import { exec, lastLines, logTail } from "./dev/exec.mjs";
import { withLock } from "./dev/lock.mjs";
import { createDatabase, dropDatabase } from "./dev/postgres.mjs";
import { createBucket, deleteBucket } from "./dev/s3.mjs";

const root = path.resolve(import.meta.dirname, "..");
const web = path.join(root, "web");

async function must(command, args) {
  const result = await exec(command, args, { cwd: root, timeout: 1_200_000 });
  if (result.code !== 0) {
    throw new Error(`${command} failed.\n${lastLines(result.stdout + result.stderr, 30)}`);
  }
  return result.stdout;
}

// Built and copied under the lock, since worktrees can share a build folder.
async function buildServer(target) {
  const format = "--message-format=json-render-diagnostics";
  const release = ["build", "--release", "--package", "redthread", "--locked", format];
  const output = await must("cargo", release);
  const built = output
    .split("\n")
    .filter((line) => line.includes('"executable":"'))
    .map((line) => JSON.parse(line).executable)
    .at(-1);
  copyFileSync(built, target);
}

const freePort = () =>
  new Promise((resolve, reject) => {
    const server = createServer();
    server.once("error", reject);
    server.listen(0, "127.0.0.1", () => {
      const { port } = server.address();
      server.close(() => resolve(port));
    });
  });

const ended = (child) =>
  new Promise((resolve) => {
    child.once("error", () => resolve(1));
    child.once("close", (code) => resolve(code ?? 1));
  });

/** Serves every component in every state, from a build of its own that never reaches the product. */
async function serveGallery(children) {
  const port = await freePort();
  const command = path.join(web, "node_modules", ".bin", "vite");
  const args = [
    "preview",
    "gallery",
    "--host",
    "127.0.0.1",
    "--port",
    String(port),
    "--strictPort",
  ];
  const gallery = spawn(command, args, { cwd: web, stdio: "ignore" });
  children.push(gallery);
  const url = `http://127.0.0.1:${port}/`;
  await untilReady(url, gallery);
  return url;
}

async function untilReady(url, server) {
  const deadline = Date.now() + 60_000;
  while (server.exitCode === null && Date.now() < deadline) {
    try {
      if ((await fetch(url)).ok) return;
    } catch {
      // Not listening yet.
    }
    await sleep(100);
  }
  throw new Error("The server didn't start.");
}

async function main() {
  await ensureContainers(root);
  console.log("Building the front end and the server.");
  await must("pnpm", ["--dir", "web", "run", "build"]);
  await must("pnpm", ["--dir", "web", "exec", "vite", "build", "gallery"]);

  const folder = mkdtempSync(path.join(tmpdir(), "redthread-e2e-"));
  const binary = path.join(folder, "redthread");
  const log = path.join(folder, "server.log");
  const name = randomBytes(6).toString("hex");
  const database = `redthread_e2e_${name}`;
  const bucket = `redthread-e2e-${name}`;
  const children = [];
  let interrupted = false;
  // Ends the children, so that the cleaning below still runs.
  const stop = () => {
    interrupted = true;
    for (const child of children) child.kill("SIGTERM");
  };
  process.on("SIGINT", stop);
  process.on("SIGTERM", stop);
  try {
    await withLock("build", () => buildServer(binary), { timeout: 1_200_000 });
    if (interrupted) return 1;
    const scenarios = path.join(folder, "scenarios");
    const generator = ["run", "--release", "--locked", "--package", "redthread-testgen", "--"];
    for (const one of [
      "clean-run",
      "login-cascade",
      "load-only",
      "regression",
      "pool-saturation",
    ]) {
      await must("cargo", [...generator, one, "--out", path.join(scenarios, one)]);
    }
    for (const one of ["ceiling", "slow-generator"]) {
      await must("cargo", [...generator, "--trouble", one, "--out", path.join(scenarios, one)]);
    }
    await createDatabase(database);
    await createBucket(bucket);
    if (interrupted) return 1;

    const port = await freePort();
    const url = `http://localhost:${port}`;
    const databaseUrl = `postgres://${postgres.user}:${postgres.password}@${postgres.host}:${postgres.port}/${database}`;
    const output = openSync(log, "a");
    const server = spawn(binary, ["all"], {
      cwd: folder,
      stdio: ["ignore", output, output],
      // Only its own settings, or it could send telemetry wherever this shell does.
      env: {
        DATABASE_URL: databaseUrl,
        JWT_KEY: randomBytes(32).toString("hex"),
        API_HOST: "127.0.0.1",
        API_PORT: String(port),
        PUBLIC_URL: url,
        // Lets each test have an address of its own, and so its own limit of failed logins.
        TRUSTED_PROXIES: "127.0.0.1",
        S3_ENDPOINT: s3.endpoint,
        S3_BUCKET: bucket,
        S3_ACCESS_KEY_ID: s3.accessKey,
        S3_SECRET_ACCESS_KEY: s3.secretKey,
      },
    });
    children.push(server);
    const serverEnded = ended(server);
    try {
      await untilReady(`${url}/readyz`, server);
      const galleryUrl = await serveGallery(children);
      if (interrupted) return 1;
      const tests = spawn(
        path.join(web, "node_modules", ".bin", "playwright"),
        ["test", ...process.argv.slice(2)],
        {
          cwd: web,
          stdio: "inherit",
          env: {
            ...process.env,
            E2E_BASE_URL: url,
            E2E_GALLERY_URL: galleryUrl,
            E2E_BINARY: binary,
            E2E_SCENARIOS: scenarios,
            E2E_DATABASE_URL: databaseUrl,
          },
        },
      );
      children.push(tests);
      const code = await ended(tests);
      if (code !== 0) console.error(`Server log:\n${logTail(readFileSync(log, "utf8"), 20)}`);
      return code;
    } catch (error) {
      console.error(`Server log:\n${logTail(readFileSync(log, "utf8"), 20)}`);
      throw error;
    } finally {
      for (const child of children) child.kill("SIGTERM");
      await serverEnded;
    }
  } finally {
    rmSync(folder, { recursive: true, force: true });
    await dropDatabase(database);
    await deleteBucket(bucket);
  }
}

process.exitCode = await main();
