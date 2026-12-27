import { createServer } from "node:net";

import { portRange } from "./config.mjs";
import { DevError } from "./errors.mjs";

function canBind(port, host) {
  return new Promise((resolve) => {
    const server = createServer();
    server.once("error", (error) => {
      // A machine without IPv6 has nothing to conflict with there.
      resolve(error.code === "EADDRNOTAVAIL" || error.code === "EAFNOSUPPORT");
    });
    server.listen({ port, host, ipv6Only: host.includes(":") }, () => {
      server.close(() => resolve(true));
    });
  });
}

// Loopback and wildcard: macOS lets a loopback bind succeed next to a
// wildcard listener.
export async function isFree(port) {
  for (const host of ["127.0.0.1", "::1", "0.0.0.0", "::"]) {
    if (!(await canBind(port, host))) return false;
  }
  return true;
}

export async function pickPorts({
  previous = {},
  reserved = new Set(),
  free = isFree,
  range = portRange,
}) {
  const taken = new Set(reserved);
  const usable = async (port) => Number.isInteger(port) && !taken.has(port) && (await free(port));
  const ports = {};
  // Keep the old ones first, so a new pick never takes the other one.
  for (const side of ["api", "web"]) {
    if (await usable(previous[side])) {
      ports[side] = previous[side];
      taken.add(previous[side]);
    }
  }
  for (const side of ["api", "web"]) {
    for (let port = range.first; ports[side] === undefined && port <= range.last; port++) {
      if (await usable(port)) {
        ports[side] = port;
        taken.add(port);
      }
    }
    if (ports[side] === undefined) {
      throw new DevError(`No free port left between ${range.first} and ${range.last}.`);
    }
  }
  return { api: ports.api, web: ports.web };
}
