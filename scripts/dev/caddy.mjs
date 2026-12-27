// The Caddy admin API. We only ever add and remove our own routes, found by
// their @id, and never replace any other part of the config.
import { setTimeout as sleep } from "node:timers/promises";

import { caddyAdmin } from "./config.mjs";
import { DevError } from "./errors.mjs";
import { httpRequest } from "./http.mjs";
import { routeId } from "./names.mjs";

export class CaddyDown extends DevError {}

const SERVERS = "/config/apps/http/servers";

async function admin(method, path, { body, etag } = {}) {
  const headers = {};
  if (body !== undefined) headers["content-type"] = "application/json";
  if (etag) headers["if-match"] = etag;
  try {
    return await httpRequest(new URL(path, caddyAdmin()), {
      method,
      headers,
      body: body === undefined ? undefined : JSON.stringify(body),
      timeout: 15_000,
    });
  } catch (error) {
    throw new CaddyDown(`Caddy's admin API doesn't answer at ${caddyAdmin()} (${error.message}).`);
  }
}

export async function readServers() {
  const response = await admin("GET", SERVERS);
  if (response.status !== 200) return { servers: {}, etag: null };
  return { servers: JSON.parse(response.body) ?? {}, etag: response.headers.etag ?? null };
}

export function listensOn(server, port) {
  return (server?.listen ?? []).some((address) => {
    const found = String(address).match(/:(\d+)(?:-(\d+))?$/);
    if (!found) return false;
    const first = Number(found[1]);
    return port >= first && port <= Number(found[2] ?? first);
  });
}

export function serversOn(servers, port) {
  return Object.keys(servers).filter((key) => listensOn(servers[key], port));
}

// Caddy turns TLS on for a whole server as soon as a route names a host, unless
// automatic HTTPS is off there. That would break every other site on the port.
export function staysPlainHttp(server, port, httpPort = 80) {
  if (server.tls_connection_policies?.length) return false;
  return server.automatic_https?.disable === true || port === httpPort;
}

export function howToStart(port) {
  return `Start it with: caddy start --config deploy/dev/Caddyfile (port ${port}).`;
}

export async function requireCaddy(port) {
  let found;
  try {
    found = await readServers();
  } catch (error) {
    if (error instanceof CaddyDown) throw new DevError(`${error.message}\n${howToStart(port)}`);
    throw error;
  }
  const keys = serversOn(found.servers, port);
  if (keys.length === 0) {
    throw new DevError(
      `Caddy is running at ${caddyAdmin()} but has no HTTP server on port ${port}.\n${howToStart(port)}`,
    );
  }
  const configured = await admin("GET", "/config/apps/http/http_port");
  const httpPort = (configured.status === 200 && JSON.parse(configured.body)) || 80;
  if (!keys.every((key) => staysPlainHttp(found.servers[key], port, httpPort))) {
    throw new DevError(
      `Caddy's server on port ${port} would switch to HTTPS once a route names a host.\nTurn automatic HTTPS off in its config: { auto_https off }`,
    );
  }
  return found.servers;
}

// Whether the host is matched by a route that isn't ours, at any depth.
export function findForeignHost(servers, host, id) {
  const wanted = host.toLowerCase();
  const search = (routes) =>
    (routes ?? []).some((route) => {
      if (route["@id"] === id) return false;
      const hosts = (route.match ?? []).flatMap((matcher) => matcher.host ?? []);
      if (hosts.some((value) => value.toLowerCase() === wanted)) return true;
      return (route.handle ?? []).some((handler) => search(handler.routes));
    });
  return Object.values(servers).some((server) => search(server.routes));
}

export function buildRoute(name, ports) {
  const proxy = (port) => ({
    handler: "reverse_proxy",
    upstreams: [{ dial: `127.0.0.1:${port}` }],
    // Keeps hot reload connected when any route on this Caddy changes.
    stream_close_delay: "24h",
  });
  return {
    "@id": routeId(name),
    match: [{ host: [`${name}.localhost`] }],
    handle: [
      {
        handler: "subroute",
        routes: [
          {
            match: [{ path: ["/api", "/api/*", "/mcp", "/mcp/*"] }],
            handle: [proxy(ports.api)],
            terminal: true,
          },
          { handle: [proxy(ports.web)] },
        ],
      },
    ],
    terminal: true,
  };
}

function canonical(value) {
  return JSON.stringify(value, (_, item) =>
    item && typeof item === "object" && !Array.isArray(item)
      ? Object.fromEntries(Object.entries(item).toSorted(([a], [b]) => (a < b ? -1 : 1)))
      : item,
  );
}

const matchesEverything = (route) => !route.match || route.match.length === 0;

// The next single change that brings one server closer to holding the route
// once, ahead of any catch-all. Null when there is nothing to do.
export function nextChange(routes, route) {
  if (!routes) return { method: "PUT", path: "/routes", body: [route] };
  const found = routes.flatMap((item, index) => (item["@id"] === route["@id"] ? [index] : []));
  if (found.length === 0) return { method: "PUT", path: "/routes/0", body: route };
  const [index] = found;
  const hidden = routes.slice(0, index).some(matchesEverything);
  if (found.length === 1 && !hidden && canonical(routes[index]) === canonical(route)) return null;
  return { method: "DELETE", path: `/routes/${found.at(-1)}` };
}

// Applies one change at a time, each guarded by the Etag of what we read.
async function converge(plan) {
  let changed = false;
  for (let attempt = 0; attempt < 100; attempt++) {
    const { servers, etag } = await readServers();
    const change = plan(servers);
    if (!change) return changed;
    const response = await admin(change.method, change.path, { body: change.body, etag });
    if (response.status === 200) {
      changed = true;
    } else if (response.status === 412) {
      await sleep(20 + Math.random() * 100);
    } else {
      throw new DevError(
        `Caddy refused the route change (${response.status}): ${response.body.trim()}`,
      );
    }
  }
  throw new DevError("Caddy's config kept changing, so the route couldn't be updated.");
}

const serverPath = (key, path) => `${SERVERS}/${encodeURIComponent(key)}${path}`;

// Returns true when something had to be changed.
export function addRoute(route, port) {
  return converge((servers) => {
    const keys = serversOn(servers, port);
    if (keys.length === 0) throw new DevError(`Caddy has no HTTP server on port ${port}.`);
    for (const key of keys) {
      const change = nextChange(servers[key].routes, route);
      if (change) return { ...change, path: serverPath(key, change.path) };
    }
    return null;
  });
}

export function removeRoute(id) {
  return converge((servers) => {
    for (const [key, server] of Object.entries(servers)) {
      const index = (server.routes ?? []).findIndex((route) => route["@id"] === id);
      if (index >= 0) return { method: "DELETE", path: serverPath(key, `/routes/${index}`) };
    }
    return null;
  });
}
