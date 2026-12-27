import { createHash } from "node:crypto";

import { DevError } from "./errors.mjs";

const prefixes = { database: "redthread_dev_", bucket: "redthread-dev-" };
// A database name and a bucket name hold 63 characters, prefix included.
export const maxNameLength = 63 - Math.max(...Object.values(prefixes).map((p) => p.length));

export function environmentName(folder) {
  const name = folder
    .normalize("NFKD")
    .replace(/\p{Mark}/gu, "")
    .toLowerCase()
    .replace(/[^a-z0-9]+/g, "-")
    .replace(/^-+|-+$/g, "");
  if (!name) {
    throw new DevError(`The folder name "${folder}" has no letters or digits to make a name from.`);
  }
  if (name.length <= maxNameLength) return name;
  const hash = createHash("sha256").update(folder).digest("hex").slice(0, 8);
  return `${name.slice(0, maxNameLength - hash.length - 1).replace(/-+$/, "")}-${hash}`;
}

export function databaseName(name) {
  return prefixes.database + name.replaceAll("-", "_");
}

export function bucketName(name) {
  return prefixes.bucket + name;
}

export function routeId(name) {
  return `redthread-dev-${name}`;
}
