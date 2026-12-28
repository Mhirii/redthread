// Runs the storage tests on each S3-compatible storage we promise to work with: RustFS, and
// SeaweedFS in a container that is removed afterwards.
import { spawn } from "node:child_process";
import { randomBytes } from "node:crypto";
import path from "node:path";

import { s3 } from "./dev/config.mjs";
import { ensureContainers } from "./dev/docker.mjs";
import { DevError } from "./dev/errors.mjs";
import { exec, lastLines } from "./dev/exec.mjs";
import { withLock } from "./dev/lock.mjs";
import { createBucket, deleteBucket } from "./dev/s3.mjs";

const root = path.resolve(import.meta.dirname, "..");
const compose = [
  "compose",
  "-f",
  path.join(root, "deploy/dev/compose.yaml"),
  "--profile",
  "storage",
];

const test = (endpoint, bucket) =>
  new Promise((resolve, reject) => {
    const child = spawn(
      "cargo",
      ["nextest", "run", "--workspace", "--locked", "--run-ignored", "only"],
      {
        cwd: root,
        stdio: "inherit",
        env: {
          ...process.env,
          S3_ENDPOINT: endpoint,
          S3_BUCKET: bucket,
          S3_ACCESS_KEY_ID: s3.accessKey,
          S3_SECRET_ACCESS_KEY: s3.secretKey,
        },
      },
    );
    child.on("error", reject);
    child.on("close", (code) => resolve(code ?? 1));
  });

async function onRustfs() {
  const bucket = `redthread-storage-${randomBytes(6).toString("hex")}`;
  await createBucket(bucket);
  try {
    return await test(s3.endpoint, bucket);
  } finally {
    await deleteBucket(bucket);
  }
}

async function onSeaweedfs() {
  try {
    const started = await exec("docker", [...compose, "up", "--detach", "--wait", "seaweedfs"], {
      timeout: 600_000,
    });
    if (started.code !== 0) {
      throw new DevError(`SeaweedFS didn't start.\n${lastLines(started.stderr, 8)}`);
    }
    return await test("http://127.0.0.1:17702", "redthread-storage");
  } finally {
    await exec("docker", [...compose, "rm", "--stop", "--force", "--volumes", "seaweedfs"]);
  }
}

try {
  await ensureContainers(root);
  // The same lock as the Rust tests, because sqlx names its databases after the tests.
  const codes = await withLock(
    "rust-tests",
    async () => {
      console.log("RustFS");
      const rustfs = await onRustfs();
      console.log("SeaweedFS");
      return [rustfs, await onSeaweedfs()];
    },
    { timeout: 1_800_000 },
  );
  process.exitCode = Math.max(...codes);
} catch (error) {
  if (!(error instanceof DevError)) throw error;
  console.error(error.message);
  process.exitCode = 1;
}
