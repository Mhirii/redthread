// A person at the API of a running Redthread, for the checks that start real servers.
import { openAsBlob, statSync } from "node:fs";
import path from "node:path";
import { setTimeout as sleep } from "node:timers/promises";

const SETTINGS = { timezone: null, date_order: null, row_time: "start", accept_broken: false };
/** How long a file may take, in milliseconds. */
const PATIENCE = 120_000;
/** States that nothing follows. */
const OVER = ["refused", "failed"];

/** Keeps its own cookies, so several people can be logged in at once. */
export class Client {
  cookies = "";

  constructor(url) {
    this.url = url;
  }

  async logIn(email, password) {
    await this.call("POST", "/api/auth/login", { email, password });
  }

  async call(method, route, body) {
    const raw = body instanceof Blob;
    const type = raw ? {} : { "content-type": "application/json" };
    const reply = await fetch(this.url + route, {
      method,
      headers: { origin: this.url, "x-redthread": "1", cookie: this.cookies, ...type },
      body: raw ? body : body && JSON.stringify(body),
    });
    const set = reply.headers.getSetCookie();
    if (set.length > 0) this.cookies = set.map((cookie) => cookie.split(";")[0]).join("; ");
    if (!reply.ok) throw new Error(`${method} ${route}: ${reply.status} ${await reply.text()}`);
    return reply.status === 204 ? null : reply.json();
  }

  /** A run in a project of its own. */
  async newRun(name) {
    const [workspace] = await this.call("GET", "/api/workspaces");
    const project = await this.call("POST", `/api/workspaces/${workspace.id}/projects`, { name });
    const inside = `/api/projects/${project.id}/campaigns`;
    const campaign = await this.call("POST", inside, { name: "Spring" });
    const about = { name: null, kind: null };
    const made = await this.call("POST", `/api/campaigns/${campaign.id}/runs`, about);
    return made.id;
  }

  async upload(runId, file) {
    const size = statSync(file).size;
    const about = { name: path.basename(file), size, injector: null, settings: SETTINGS };
    const made = await this.call("POST", `/api/runs/${runId}/files`, about);
    const content = await openAsBlob(file);
    for (const part of made.missing) {
      const from = (part - 1) * made.part_size;
      const piece = content.slice(from, from + made.part_size);
      await this.call("PUT", `/api/files/${made.id}/parts/${part}`, piece);
    }
    await this.call("POST", `/api/files/${made.id}/complete`);
  }

  /** Waits until all files of a run are like this, and returns them. */
  async until(runId, ready) {
    return this.wait(async () => {
      const { files: found } = await this.call("GET", `/api/runs/${runId}`);
      const stuck =
        found.find(({ state }) => OVER.includes(state)) ?? found.find((one) => !ready(one));
      return {
        done: found.every((one) => ready(one)) && found,
        state: stuck?.state,
        what: "a file",
      };
    });
  }

  /** Waits until the script of a run is matched with its results, and returns what that shows. */
  async matched(runId) {
    await this.wait(async () => {
      const { script } = await this.call("GET", `/api/runs/${runId}`);
      return { done: script?.state === "read", state: script?.state, what: "the script" };
    });
    return this.call("GET", `/api/runs/${runId}/script`);
  }

  /** Waits until the results of a run are analyzed, and returns what they show. */
  async analyzed(runId) {
    return this.wait(async () => {
      const { state, result } = await this.call("GET", `/api/runs/${runId}/analysis`);
      return { done: state === "read" && result, state, what: "the analysis" };
    });
  }

  /** Asks until it is done, and says how far it came when it never is. */
  async wait(ask) {
    const deadline = Date.now() + PATIENCE;
    for (;;) {
      const { done, state, what } = await ask();
      if (done) return done;
      if (Date.now() > deadline || OVER.includes(state)) throw new Error(`${what} is ${state}`);
      await sleep(100);
    }
  }
}
