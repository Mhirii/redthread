import { homedir } from "node:os";
import { join } from "node:path";

// Development-only credentials, the same as in deploy/dev/compose.yaml.
export const postgres = {
  container: "redthread-dev-postgres",
  user: "redthread",
  password: "redthread-dev-only",
  host: "127.0.0.1",
  port: 17700,
};

export const s3 = {
  container: "redthread-dev-rustfs",
  endpoint: "http://127.0.0.1:17701",
  region: "us-east-1",
  accessKey: "redthread-dev",
  secretKey: "redthread-dev-only-secret",
};

export const grafana = {
  container: "redthread-dev-grafana",
  page: "http://127.0.0.1:17703/d/redthread",
  endpoint: "http://127.0.0.1:17704",
};

// The password of each worktree's test user, on its own database of synthetic data.
export const testPassword = "redthread-dev-only";

export const portRange = { first: 7700, last: 7799 };

export function stateDir() {
  const { REDTHREAD_DEV_STATE, XDG_STATE_HOME } = process.env;
  if (REDTHREAD_DEV_STATE) return REDTHREAD_DEV_STATE;
  return join(XDG_STATE_HOME || join(homedir(), ".local", "state"), "redthread-dev");
}

export function caddyAdmin() {
  return process.env.REDTHREAD_CADDY_ADMIN || "http://localhost:2019";
}

export function caddyPort() {
  return Number(process.env.REDTHREAD_DEV_PORT || 8888);
}

export function address(name) {
  return `http://${name}.localhost:${caddyPort()}`;
}
