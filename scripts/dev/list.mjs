import { address } from "./config.mjs";
import { isRunning } from "./servers.mjs";
import { listEntries } from "./state.mjs";

export async function list({ json = false } = {}) {
  const rows = await Promise.all(
    listEntries().map(async (entry) => ({
      name: entry.name,
      address: address(entry.name),
      ports: entry.ports,
      status: (await isRunning(entry)) ? "running" : "stopped",
      path: entry.path,
    })),
  );
  if (json) {
    process.stdout.write(`${JSON.stringify(rows, null, 2)}\n`);
    return;
  }
  if (rows.length === 0) {
    process.stdout.write("No environments.\n");
    return;
  }
  const table = [
    ["NAME", "ADDRESS", "API", "WEB", "STATUS", "PATH"],
    ...rows.map((row) =>
      [row.name, row.address, row.ports.api, row.ports.web, row.status, row.path].map(String),
    ),
  ];
  const widths = table[0].map((_, column) => Math.max(...table.map((line) => line[column].length)));
  for (const line of table) {
    process.stdout.write(
      `${line
        .map((cell, i) => cell.padEnd(widths[i]))
        .join("  ")
        .trimEnd()}\n`,
    );
  }
}
