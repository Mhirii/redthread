/* The report of a real campaign as a page, from the login cascade. */
import { randomUUID } from "node:crypto";
import { readFileSync } from "node:fs";
import { readFile } from "node:fs/promises";
import path from "node:path";

import {
  button,
  choose,
  expect,
  expectAccessible,
  heading,
  openRun,
  openTab,
  test,
  text,
} from "./fixtures.mjs";

const words = text.report;
const { put, sla } = text.results;
const scenario = (what) =>
  readFileSync(path.join(process.env.E2E_SCENARIOS, "login-cascade", what));
const file = (name) => ({ name, mimeType: "text/plain", buffer: scenario(name) });

const CAUSE = "The session store is full";
const WHY = "Every login waits for a free place in the session store.";

test.use({ viewport: { width: 1440, height: 900 }, contextOptions: { reducedMotion: "reduce" } });

/** The board with the login that fails, and the cause that someone confirmed for it. */
async function explained(page, email) {
  const run = await openRun(page, email);
  await choose(page, file("script.jmx"), file("results.jtl"));
  await expect(page.getByText(put.sla)).toBeVisible({ timeout: 20_000 });
  await openTab(page, "files");
  await page.getByLabel(sla.fields.average).fill("1000");
  await page.getByLabel(sla.fields.p90).fill("2000");
  await page.getByLabel(sla.fields.failed).fill("1");
  await button(page, sla.save).click();
  await expect(page.getByText(put.ready)).toBeVisible({ timeout: 20_000 });
  await button(page, put.button).click();
  await expect(page).toHaveURL(/\/campaigns\/[^/]+\/board/u);
  const cards = page.locator(".react-flow .card");
  await expect(cards).toHaveCount(1);

  const [, campaign] = /campaigns\/([^/]+)\/board/u.exec(page.url());
  const change = async (...ops) => {
    const reply = await page.request.post(`/api/campaigns/${campaign}/board/changes`, {
      data: { batch: randomUUID(), ops },
      headers: { Origin: new URL(page.url()).origin },
    });
    expect(reply.status(), await reply.text()).toBe(200);
  };
  const symptom = await cards.locator("xpath=ancestor::*[@data-id][1]").getAttribute("data-id");
  const [home, cause] = [randomUUID(), randomUUID()];
  const person = { type: "person" };
  await change(
    { type: "add_problem", id: home, name: "Login", place: null },
    {
      type: "add_node",
      id: cause,
      home: { problem: home, place: null },
      level: "internal",
      content: {
        title: CAUSE,
        body: WHY,
        by_person: [],
        kind: { type: "root_cause", runs: [run], confirmed: null, left_out: null },
      },
    },
    {
      type: "add_link",
      id: randomUUID(),
      from: cause,
      to: symptom,
      level: "internal",
      content: { kind: "causes", rationale: "", rationale_by: person, side_by: person },
    },
    { type: "set_cause", id: cause, confirmed: true },
  );
  return { run, campaign, change, symptom, cause, home };
}

const sentence = (page, said) =>
  page.getByRole("article").getByRole("textbox").filter({ hasText: said }).first();

test("a report is written from the board, and a sentence shows what it rests on", async ({
  page,
  email,
}) => {
  await explained(page, email);
  await page.getByRole("link", { name: words.open, exact: true }).click();
  await expect(page).toHaveURL(/\/campaigns\/[^/]+\/report/u);
  await button(page, words.empty.write).click();

  await expect(heading(page, words.parts.findings)).toBeVisible();
  await expect(page.getByRole("heading", { name: CAUSE })).toBeVisible();
  await expectAccessible(page);

  await sentence(page, WHY).click();
  const beside = page.getByRole("complementary", { name: words.beside.label });
  await expect(beside.getByRole("button", { name: CAUSE })).toBeVisible();
  await expect(beside).toContainText(WHY);
  await expectAccessible(page);

  // The symptom's own sentence shows what was measured for it.
  await sentence(page, "Login fails:").click();
  await expect(beside.getByRole("button", { name: "Login fails" })).toBeVisible();
  await expect(beside.getByRole("table").first()).toBeVisible();

  // How the run went, at a glance.
  const strip = page.getByRole("list", { name: words.strip.label });
  await expect(strip.getByRole("listitem")).toHaveCount(1);
  await expect(strip).toContainText(words.strip.over.replace("{count}", "3"));

  // Each run has its chart, and the numbers of the downloaded file.
  const report = page.getByRole("article");
  await expect(report.getByRole("slider", { name: /average response time/iu })).toBeVisible();
  const downloaded = page.waitForEvent("download");
  await button(page, words.file.open).click();
  await button(page, words.file.download).click();
  const got = await readFile(await (await downloaded).path(), "utf8");
  const table = report.getByRole("table", { name: "Run 1, in seconds" });
  const shown = await table
    .getByRole("row")
    .evaluateAll((rows) => rows.map((row) => [...row.children].map((cell) => cell.textContent)));
  expect(shown.length).toBeGreaterThan(3);
  const [, results] = got.split(`## ${words.parts.results}`);
  const written = results
    .split("\n")
    .filter((line) => line.startsWith("|") && !/^\|[\s|:-]+$/u.test(line))
    .map((line) =>
      line
        .slice(1, -1)
        .split(/(?<!\\)\|/u)
        .map((cell) => cell.replaceAll(/\*\*|\\/gu, "").trim()),
    );
  expect(written.slice(0, shown.length)).toEqual(shown);
  await expectAccessible(page);

  // It is still there after a reload, and the board says that it's written.
  await page.reload();
  await expect(page.getByRole("heading", { name: CAUSE })).toBeVisible();
  await page.getByRole("link", { name: text.bar.board, exact: true }).click();
  // The board says that it's written: it no longer offers to write it.
  await expect(page.locator(".react-flow .card").first()).toBeVisible();
  await expect(page.getByRole("link", { name: words.title, exact: true })).toBeVisible();
  await expect(page.getByRole("link", { name: words.open, exact: true })).toHaveCount(0);
});

test("own words stay after an update, and what changed is marked until someone says it's still true", async ({
  page,
  email,
}) => {
  test.slow();
  const { campaign, change, symptom } = await explained(page, email);
  await page.goto(`/campaigns/${campaign}/report`);
  await button(page, words.empty.write).click();
  const report = page.getByRole("article");
  const beside = page.getByRole("complementary", { name: words.beside.label });
  const field = (said) => report.getByRole("textbox").filter({ hasText: said });
  const mine = "Nobody could log in, because the session store was full.";

  await field(WHY).focus();
  await page.keyboard.press("ControlOrMeta+a");
  await page.keyboard.type(mine);
  await page.keyboard.press("Escape");
  await expect(beside).toContainText(words.beside.yours);
  await page.reload();
  await expect(field(mine)).toBeVisible();

  // Another analysis measures something else.
  const measured = {
    metric: "error_rate",
    value: { type: "share", ratio: 123_000 },
    limit: { type: "share", ratio: 10_000 },
    per_run: [],
  };
  await change({ type: "set_findings", id: symptom, measured, consequences: [] });
  const marks = report.getByText(words.moved);
  await expect(marks).toHaveCount(1);
  await field("Login fails:").focus();
  await expect(beside).toContainText("12.3%");
  await expectAccessible(page);
  await button(page, words.beside.stillTrue).click();
  await expect(marks).toHaveCount(0);

  const made = await page.request.post(`/api/campaigns/${campaign}/runs`, {
    data: { name: null, kind: null },
    headers: { Origin: new URL(page.url()).origin },
  });
  const { id: second } = await made.json();
  await page.goto(`/runs/${second}`);
  await choose(page, {
    name: "results.jtl",
    mimeType: "text/plain",
    buffer: readFileSync(path.join(process.env.E2E_SCENARIOS, "clean-run", "results.jtl")),
  });
  const analysis = async () => (await page.request.get(`/api/runs/${second}/analysis`)).json();
  await expect.poll(async () => (await analysis()).result, { timeout: 60_000 }).toBeTruthy();

  await page.goto(`/campaigns/${campaign}/report`);
  const standing = page.getByRole("region", { name: words.standing.label });
  await expect(standing).toContainText(words.beside.newRun.replace("{run}", "Run 2"));
  await expect(report.getByText("Run 2")).toHaveCount(0);
  await button(page, words.beside.update).click();
  await expect(standing).toContainText(words.beside.upToDate);
  await expect(report.getByText("Run 2").first()).toBeVisible();
  await expect(field(mine)).toBeVisible();
  await expectAccessible(page);
});

test("the client's version has its own words, and a dashed line for what is hidden", async ({
  page,
  email,
}) => {
  test.slow();
  const { campaign, change, symptom, cause } = await explained(page, email);
  const report = page.getByRole("article");
  const beside = page.getByRole("complementary", { name: words.beside.label });
  const field = (said) => report.getByRole("textbox").filter({ hasText: said });
  const which = page.getByRole("group", { name: words.client.which });
  const { level } = text.board.panel;
  const theirFile = async () => {
    await button(page, words.file.open).click();
    await expect(button(page, words.export.client)).toHaveAttribute("aria-pressed", "true");
    await expect(page.getByRole("group", { name: words.file.runs })).toBeVisible();
    const got = page.waitForEvent("download");
    await button(page, words.file.download).click();
    return readFile(await (await got).path(), "utf8");
  };

  await page.goto(`/campaigns/${campaign}/report`);
  await button(page, words.empty.write).click();
  await expect(field(WHY)).toBeVisible();
  await which.getByText(level.client).click();
  await expect(report).toHaveCount(0);
  await button(page, words.empty.write).click();
  await expect(report).toContainText(words.client.version);
  const dashed = report.getByText(words.client.hidden.replace("{name}", CAUSE));
  await expect(dashed).toBeVisible();
  await expect(field(WHY)).toHaveCount(0);
  await expect(beside).toContainText(words.client.onBoard);
  await expectAccessible(page);
  expect(await theirFile()).not.toContain(CAUSE);

  await change(
    ...[symptom, cause].flatMap((id) => [
      { type: "verify", item: { type: "node", id } },
      { type: "publish", item: { type: "node", id } },
    ]),
  );
  await button(page, words.beside.update).click();
  await expect(field(WHY)).toBeVisible();
  await expect(dashed).toHaveCount(0);

  const theirs = "Too many people were logged in at the same time.";
  await field(WHY).focus();
  await page.keyboard.press("ControlOrMeta+a");
  await page.keyboard.type(theirs);
  await page.keyboard.press("Escape");
  await expect(beside).toContainText(words.beside.yours);
  await expectAccessible(page);
  const sent = await theirFile();
  expect(sent).toContain(`### 1. ${CAUSE}`);
  expect(sent).toContain(theirs);

  await which.getByText(level.internal).click();
  await expect(report).toContainText(words.version);
  await expect(field(WHY)).toBeVisible();
  await expect(field(theirs)).toHaveCount(0);
});

const nodeItem = (id) => ({ type: "node", id });
const newCard = (home, id, title, kind) => ({
  type: "add_node",
  id,
  home: { problem: home, place: null },
  level: "internal",
  content: { title, body: "", by_person: [], kind },
});

test("many cards are shown to the client in one step, and hidden again in one", async ({
  page,
  email,
}) => {
  test.slow();
  const { run, campaign, change, symptom, cause } = await explained(page, email);
  const { many } = words.client;
  const { publish, check } = text.board.panel;
  const [home, second, idea] = [randomUUID(), randomUUID(), randomUUID()];
  await change(
    { type: "add_problem", id: home, name: "Database", place: null },
    newCard(home, second, "The pool is too small", {
      type: "root_cause",
      runs: [run],
      confirmed: null,
      left_out: null,
    }),
    newCard(home, idea, "Maybe the network", {
      type: "hypothesis",
      runs: [run],
      status: { type: "open" },
      would_settle: "",
      left_out: null,
    }),
    { type: "set_cause", id: second, confirmed: true },
    ...[symptom, cause, second].map((id) => ({ type: "verify", item: nodeItem(id) })),
  );
  const levels = async () => {
    // The board comes as a stream, and its first message is all of it.
    const { board } = await page.evaluate(
      async (address) =>
        new Promise((resolve) => {
          const source = new EventSource(address);
          source.addEventListener("board", ({ data }) => {
            source.close();
            resolve(JSON.parse(data));
          });
        }),
      `/api/campaigns/${campaign}/board`,
    );
    return [symptom, cause, second, idea].map((id) => board.nodes[id].visibility.level);
  };

  await page.goto(`/campaigns/${campaign}/report?version=client`);
  let steps = 0;
  page.on("request", (request) => {
    if (request.url().endsWith("/board/changes")) steps += 1;
  });
  await button(page, many.open).press("Enter");
  const list = page.getByRole("dialog", { name: many.title });
  await expect(list.getByRole("checkbox", { checked: true })).toHaveCount(0);
  await expect(list.getByRole("checkbox", { name: "Maybe the network" })).toBeDisabled();
  await expect(list).toContainText(check.confirmFirst);
  await expectAccessible(page);
  await list.getByRole("button", { name: many.next }).press("Enter");
  await expect(list).toContainText(many.none);
  await list.getByRole("button", { name: many.allCauses }).press("Enter");
  await expect(list.getByRole("checkbox", { checked: true })).toHaveCount(3);
  await expect(list.getByRole("checkbox", { name: "Login fails" })).toBeDisabled();
  await expect(list).toContainText(many.comesWith.replace("{card}", CAUSE));
  await expectAccessible(page);

  await list.getByRole("button", { name: many.next }).press("Enter");
  const asked = page.getByRole("alertdialog");
  const titles = ["Login fails", CAUSE, "The pool is too small"];
  await Promise.all(titles.map(async (title) => expect(asked).toContainText(title)));
  await expect(asked).not.toContainText("Maybe the network");
  expect(await levels()).toEqual(["internal", "internal", "internal", "internal"]);
  await expect(asked.getByRole("button", { name: publish.keep })).toBeFocused();
  await expectAccessible(page);
  await asked.getByRole("button", { name: publish.confirm }).press("Enter");
  await expect(button(page, many.open)).toBeFocused();
  await expect.poll(levels).toEqual(["public", "public", "public", "internal"]);
  expect(steps).toBe(1);

  await button(page, many.hideAgain).click();
  await expect.poll(levels).toEqual(["internal", "internal", "internal", "internal"]);
  expect(steps).toBe(2);
});

test("a recommendation that isn't connected to a cause isn't counted, and the page says so", async ({
  page,
  email,
}) => {
  const { campaign, change, cause, home } = await explained(page, email);
  const FIX = "Make the session store larger";
  const fix = randomUUID();
  await change({
    type: "add_node",
    id: fix,
    home: { problem: home, place: null },
    level: "internal",
    content: {
      title: FIX,
      body: "",
      by_person: [],
      kind: { type: "recommendation", status: "open", effort: "", values: [] },
    },
  });
  await page.goto(`/campaigns/${campaign}/report`);
  const said = page.getByText(words.unconnected.one.replace("{count}", "1"));
  const which = page.getByRole("group", { name: words.client.which });
  const counts = (count) => page.getByText(words.empty.fixes.many.replace("{count}", count));
  await expect(counts("0")).toBeVisible();
  await expect(said).toBeVisible();
  await expectAccessible(page);

  await button(page, words.empty.write).click();
  await expect(heading(page, words.parts.fixes)).toBeVisible();
  await expect(said.filter({ visible: true })).toHaveCount(1);
  await expect(page.getByRole("article")).not.toContainText(FIX);
  await expectAccessible(page);
  const downloaded = page.waitForEvent("download");
  await button(page, words.file.open).click();
  await button(page, words.file.download).click();
  const got = await readFile(await (await downloaded).path(), "utf8");
  expect(got).not.toContain("connected to a confirmed cause");
  // The client's version doesn't talk about it.
  await which.getByText(text.board.panel.level.client).click();
  await expect(button(page, words.empty.write)).toBeVisible();
  await expect(said).toHaveCount(0);
  await which.getByText(text.board.panel.level.internal).click();
  await expect(said.filter({ visible: true })).toHaveCount(1);

  await change({
    type: "add_link",
    id: randomUUID(),
    from: fix,
    to: cause,
    level: "internal",
    content: {
      kind: "fixes",
      rationale: "",
      rationale_by: { type: "person" },
      side_by: { type: "person" },
    },
  });
  await expect(said).toHaveCount(0);
  await button(page, words.beside.update).click();
  await expect(page.getByRole("article")).toContainText(FIX);
});

test("a card that nobody has checked is checked, ticked and shown in the same list, by keyboard", async ({
  page,
  email,
}) => {
  const { campaign, change, cause, home } = await explained(page, email);
  const FIX = "Make the session store larger";
  const { many } = words.client;
  const { publish, check } = text.board.panel;
  const fix = randomUUID();
  const kind = { type: "recommendation", status: "open", effort: "", values: [] };
  await change(newCard(home, fix, FIX, kind));
  const rationale = {
    rationale: "",
    rationale_by: { type: "person" },
    side_by: { type: "person" },
  };
  await change({
    type: "add_link",
    id: randomUUID(),
    from: fix,
    to: cause,
    level: "internal",
    content: { kind: "fixes", ...rationale },
  });

  await page.goto(`/campaigns/${campaign}/report?version=client`);
  await button(page, many.open).press("Enter");
  const list = page.getByRole("dialog", { name: many.title });
  const box = list.getByRole("checkbox", { name: FIX });
  await expect(box).toBeDisabled();
  await expect(box).toHaveAccessibleDescription(new RegExp(check.checkFirst, "u"));
  const done = list.getByRole("button", { name: check.done, description: FIX });
  await expect(done).toBeVisible();
  await expectAccessible(page);

  await done.press("Enter");
  await expect(box).toBeEnabled();
  await expect(box).toBeFocused();
  await expect(box).not.toBeChecked();
  await expect(done).toHaveCount(0);
  await expectAccessible(page);
  await page.keyboard.press("Space");
  await expect(box).toBeChecked();
  await list.getByRole("button", { name: many.next }).press("Enter");
  const asked = page.getByRole("alertdialog");
  await expect(asked).toContainText(FIX);
  await asked.getByRole("button", { name: publish.confirm }).press("Enter");
  await expect(button(page, many.open)).toBeFocused();
  await button(page, many.open).press("Enter");
  await expect(list).toBeVisible();
  await expect(box).toHaveCount(0);
});
