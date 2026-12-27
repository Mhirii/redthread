// Development only: it stands where the Redthread server will be, and goes away
// when task 2 brings that server.
import { createServer } from "node:http";
import { parseArgs } from "node:util";

const { values } = parseArgs({ options: { port: { type: "string" }, name: { type: "string" } } });

function json(response, body) {
  response.writeHead(200, { "content-type": "application/json" });
  response.end(JSON.stringify(body));
}

createServer((request, response) => {
  const path = request.url.split("?")[0];
  if (path === "/api/health") return json(response, { name: values.name });
  if (path === "/mcp") return json(response, { name: values.name, mcp: "stand-in" });
  if (path === "/api/events") {
    response.writeHead(200, { "content-type": "text/event-stream", "cache-control": "no-cache" });
    response.flushHeaders();
    let count = 0;
    const timer = setInterval(() => response.write(`data: ${++count}\n\n`), 1_000);
    response.on("close", () => clearInterval(timer));
    return;
  }
  response.writeHead(404, { "content-type": "text/plain" });
  response.end("not found\n");
}).listen(Number(values.port), "127.0.0.1");
