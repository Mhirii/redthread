import { setTimeout as sleep } from "node:timers/promises";

import { postgres } from "./config.mjs";
import { DevError } from "./errors.mjs";
import { exec, lastLines } from "./exec.mjs";

export const quoteIdentifier = (value) => `"${value.replaceAll('"', '""')}"`;
export const quoteLiteral = (value) => `'${value.replaceAll("'", "''")}'`;

async function query(sql) {
  const args = ["exec", postgres.container, "psql", "-X", "-U", postgres.user, "-d", "postgres"];
  const result = await exec("docker", [...args, "-v", "ON_ERROR_STOP=1", "-tAc", sql]);
  if (result.code !== 0) throw new DevError(`Postgres: ${lastLines(result.stderr, 3)}`);
  return result.stdout.trim();
}

export async function databaseExists(name) {
  return (await query(`SELECT 1 FROM pg_database WHERE datname = ${quoteLiteral(name)}`)) === "1";
}

export async function createDatabase(name) {
  for (let attempt = 1; ; attempt++) {
    try {
      await query(`CREATE DATABASE ${quoteIdentifier(name)}`);
      return;
    } catch (error) {
      // Two databases can't be copied from the template at the same moment.
      if (attempt >= 20 || !error.message.includes("being accessed by other users")) throw error;
      await sleep(200);
    }
  }
}

export async function dropDatabase(name) {
  await query(`DROP DATABASE IF EXISTS ${quoteIdentifier(name)} WITH (FORCE)`);
}
