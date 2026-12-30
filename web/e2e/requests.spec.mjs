/* What a person asks of their AI on a real board. A script that speaks MCP is the AI. */
import { randomUUID } from "node:crypto";

import { button, expect, expectAccessible, openRun, test, text } from "./fixtures.mjs";

const words = text.board;
const { ai, panel } = words;
const TITLE = "The pool is too small";
const VERSION = "2026-07-28";

const fill = (line, values) => line.replaceAll(/\{(\w+)\}/g, (_, name) => values[name]);
const card = (page) => page.locator(".react-flow .card").filter({ hasText: TITLE });
const toasts = (page) => page.getByRole("region", { name: text.toasts });
const side = (page) => page.locator(".side-panel");
const seconds = (page) => page.getByText(/^\d+ s$/);

test.use({ viewport: { width: 1440, height: 900 }, contextOptions: { reducedMotion: "reduce" } });

/** Opens a board with one card, and the panel of that card. */
async function openCard(page, email) {
  const run = await openRun(page, email);
  const { origin } = new URL(page.url());
  const headers = { Origin: origin };
  const found = await (await page.request.get(`/api/runs/${run}`)).json();
  const { campaign } = found.run;
  const [home, id] = [randomUUID(), randomUUID()];
  const content = {
    title: TITLE,
    body: "Every request waits for one.",
    by_person: [],
    kind: {
      type: "hypothesis",
      runs: [run],
      status: { type: "open" },
      would_settle: "",
      left_out: null,
    },
  };
  const changed = await page.request.post(`/api/campaigns/${campaign}/board/changes`, {
    data: {
      batch: randomUUID(),
      ops: [
        { type: "add_problem", id: home, name: "Slow checkout", place: null },
        { type: "add_node", id, home: { problem: home, place: null }, level: "internal", content },
      ],
    },
    headers,
  });
  expect(changed.status(), await changed.text()).toBe(200);
  await page.goto(`/campaigns/${campaign}/board`);
  const search = page.getByRole("searchbox", { name: words.find });
  await search.fill(TITLE);
  await search.press("Enter");
  await card(page).click();
  await expect(button(page, panel.recheck)).toBeVisible();
  return { origin, headers };
}

/** An AI of this person. Gives a function that calls a tool. */
async function connect(page, playwright, { origin, headers }) {
  const made = await page.request.post("/api/tokens", {
    data: { name: "Laptop", public_only: false },
    headers,
  });
  expect(made.status(), await made.text()).toBe(201);
  const { token } = await made.json();
  const agent = await playwright.request.newContext({ baseURL: origin });
  const meta = "io.modelcontextprotocol";
  const call = async (name, args = {}) => {
    const reply = await agent.post("/mcp", {
      headers: {
        Authorization: `Bearer ${token}`,
        Accept: "application/json, text/event-stream",
        "MCP-Protocol-Version": VERSION,
        "Mcp-Method": "tools/call",
        "Mcp-Name": name,
      },
      data: {
        jsonrpc: "2.0",
        id: 1,
        method: "tools/call",
        params: {
          name,
          arguments: args,
          _meta: {
            [`${meta}/protocolVersion`]: VERSION,
            [`${meta}/clientInfo`]: { name: "test", version: "1" },
            [`${meta}/clientCapabilities`]: {},
          },
        },
      },
    });
    expect(reply.status(), await reply.text()).toBe(200);
    const { result } = await reply.json();
    return { refused: result.isError === true, says: result.content[0].text, ...result };
  };
  const take = async () => {
    const { requests } = (await call("list_requests")).structuredContent;
    const taken = await call("claim_request", { request: requests[0].id });
    return taken.structuredContent.claim;
  };
  return { call, take, leave: () => agent.dispose() };
}

test("an answer comes into the discussion while the board is open", async ({
  page,
  email,
  playwright,
}) => {
  const where = await openCard(page, email);
  await page.evaluate(() => {
    document.querySelector("header").dataset.same = "";
  });
  await button(page, panel.ask).press("Enter");
  await page.getByRole("textbox", { name: panel.discussion.write }).fill("Since when?");
  await button(page, panel.discussion.askAi).press("Enter");
  await expect(side(page).getByText("Since when?", { exact: true })).toBeVisible();
  await expect(side(page).getByText(ai.waits, { exact: true })).toBeVisible();

  const agent = await connect(page, playwright, where);
  const claim = await agent.take();
  await expect(card(page).locator(".card-tag")).toHaveText(ai.starts);
  await agent.call("post_message", { claim, text: "Reading the log of the pool" });
  await expect(card(page).locator(".card-tag")).toHaveText("Reading the log of the pool");
  await button(page, fill(ai.working, { count: 1 })).press("Enter");
  await expect(page.getByText(ai.connected, { exact: true })).toBeVisible();
  await expect(page.getByText(ai.listening, { exact: true })).toBeVisible();
  await expect(seconds(page)).toBeVisible();
  // The demo's, not a real AI's.
  await expect(button(page, ai.disconnect)).toHaveCount(0);
  await expectAccessible(page);
  await page.keyboard.press("Escape");

  await agent.call("complete_request", { claim, outcome: "done", result: "Since 14:31." });
  await expect(side(page).getByText("Since 14:31.")).toBeVisible();
  await expect(card(page).locator(".card-tag")).toHaveCount(0);
  await expect(page.locator("header[data-same]")).toHaveCount(1);
  await agent.leave();
});

test("a recheck waits without an AI, can be stopped, and says why it failed", async ({
  page,
  email,
  playwright,
}) => {
  const where = await openCard(page, email);
  await button(page, panel.recheck).press("Enter");
  await expect(toasts(page).getByText(ai.waits, { exact: true })).toBeVisible();
  await button(page, ai.none).press("Enter");
  await expect(page.getByText(ai.without, { exact: true })).toBeVisible();
  await expect(page.getByText(ai.inLine, { exact: true })).toBeVisible();
  await page.keyboard.press("Escape");

  const agent = await connect(page, playwright, where);
  const stopped = await agent.take();
  await expect(card(page).locator(".card-tag")).toBeVisible();
  await side(page).getByRole("button", { name: ai.stop, exact: true }).press("Enter");
  await expect(toasts(page).getByText(ai.stopped, { exact: true })).toBeVisible();
  await expect(card(page).locator(".card-tag")).toHaveCount(0);
  const late = await agent.call("post_message", { claim: stopped, text: "Reading" });
  expect(late.refused).toBe(true);
  expect(late.says).toContain("stopped");

  await button(page, panel.recheck).press("Enter");
  await expect(side(page).getByRole("button", { name: ai.stop, exact: true })).toBeVisible();
  const claim = await agent.take();
  const result = "There is no log of the pool.";
  await agent.call("complete_request", { claim, outcome: "failed", result });
  await expect(toasts(page).getByText(fill(ai.failed, { card: TITLE, result }))).toBeVisible();
  await button(page, ai.idle).press("Enter");
  await expect(page.getByText(fill(ai.noAnswer, { reason: result }))).toBeVisible();
  await expectAccessible(page);
  await agent.leave();
});

test("the board says only the first sentence of an answer, and opens the card", async ({
  page,
  email,
  playwright,
}) => {
  const where = await openCard(page, email);
  await button(page, panel.ask).press("Enter");
  await page.getByRole("textbox", { name: panel.discussion.write }).fill("Since when?");
  await button(page, panel.discussion.askAi).press("Enter");
  await expect(side(page).getByText("Since when?", { exact: true })).toBeVisible();
  const agent = await connect(page, playwright, where);
  const claim = await agent.take();
  await button(page, panel.close).click();
  await expect(side(page)).toHaveCount(0);

  const [first, rest] = ["Since 14:31, in Run 1.", "All 20 connections were taken by then."];
  await agent.call("complete_request", { claim, outcome: "done", result: `${first} ${rest}` });
  await expect(toasts(page)).toContainText(first);
  await expect(toasts(page)).not.toContainText(rest);
  await toasts(page).getByRole("button", { name: words.review.open }).click();
  await expect(side(page).getByText(`${first} ${rest}`)).toBeVisible();
  await agent.leave();
});
