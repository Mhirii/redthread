/* The report of a real campaign as a file, for us and for a client. */
import { randomUUID } from "node:crypto";
import { readFile } from "node:fs/promises";

import {
  button,
  choose,
  expect,
  expectAccessible,
  jtl,
  logIn,
  manage,
  openRun,
  password,
  test,
  text,
} from "./fixtures.mjs";

const words = text.report.file;
const choices = text.report.export;

const item = (id) => ({ type: "node", id });
const person = { type: "person" };

const card = (id, home, title, body, kind) => ({
  type: "add_node",
  id,
  home: { problem: home, place: null },
  level: "internal",
  content: { title, body, by_person: [], kind },
});

const causes = (from, to) => ({
  type: "add_link",
  id: randomUUID(),
  from,
  to,
  level: "internal",
  content: { kind: "causes", rationale: "", rationale_by: person, side_by: person },
});

const publish = (id) => [
  { type: "verify", item: item(id) },
  { type: "publish", item: item(id) },
];

async function download(page) {
  const file = page.waitForEvent("download");
  await button(page, words.download).click();
  const got = await file;
  return { name: got.suggestedFilename(), file: await readFile(await got.path(), "utf8") };
}

test("a client's file holds the published chain and nothing else", async ({
  page,
  email,
  browser,
}) => {
  const run = await openRun(page, email);
  const start = Date.UTC(2026, 2, 3, 9);
  const lines = Array.from({ length: 120 }, (_, at) => `${start + at * 1000},250,Pay,T 1-1,true`);
  await choose(page, jtl("load.jtl", lines));
  const { origin } = new URL(page.url());
  const found = await (await page.request.get(`/api/runs/${run}`)).json();
  const { campaign } = found.run;
  const { name } = await (await page.request.get(`/api/campaigns/${campaign}`)).json();
  const unexplained = async () =>
    (await page.request.get(`/api/campaigns/${campaign}/report/unexplained`)).json();
  const change = async (...ops) => {
    const reply = await page.request.post(`/api/campaigns/${campaign}/board/changes`, {
      data: { batch: randomUUID(), ops },
      headers: { Origin: origin },
    });
    expect(reply.status(), await reply.text()).toBe(200);
  };
  const analysis = async () => (await page.request.get(`/api/runs/${run}/analysis`)).json();
  await expect.poll(async () => (await analysis()).result, { timeout: 60_000 }).toBeTruthy();

  const [home, symptom, idea, cause] = [1, 2, 3, 4].map(() => randomUUID());
  await change(
    { type: "add_problem", id: home, name: "Pay", place: null },
    card(symptom, home, "Pay is slow", "Pay takes twice as long as before.", {
      type: "symptom",
      run,
      time: null,
      measured: null,
      consequences: [],
    }),
    card(idea, home, "The pool is exhausted", "Each payment waits for a zebra.", {
      type: "hypothesis",
      runs: [run],
      status: { type: "open" },
      would_settle: "",
      left_out: null,
    }),
    card(cause, home, "An index is missing", "Each payment reads the whole table.", {
      type: "root_cause",
      runs: [run],
      confirmed: null,
      left_out: null,
    }),
    causes(idea, symptom),
    causes(cause, idea),
    { type: "set_hypothesis", id: idea, verdict: { type: "confirmed" } },
    { type: "set_cause", id: cause, confirmed: true },
  );
  await expect.poll(async () => (await unexplained()).causes).toBe(1);

  // Before the file goes out, the page says what the client can't see.
  await page.goto(`/campaigns/${campaign}`);
  await button(page, words.open).click();
  await expect(page.getByText(words.hidden)).toBeHidden();
  await button(page, choices.client).click();
  await expect(page.getByText(words.hidden)).toBeVisible();
  await expect(page.getByText(words.causes.one.replace("{count}", "1"))).toBeVisible();
  await expect(button(page, choices.few)).toHaveAttribute("aria-pressed", "true");
  await expectAccessible(page);
  await button(page, words.cancel).click();

  await change(...publish(symptom), ...publish(cause));
  await button(page, words.open).click();
  await button(page, choices.client).click();
  await expect(page.getByText(words.allExplained)).toBeVisible();
  const client = await download(page);
  expect(client.name).toBe(`${name}.md`);
  expect(client.file).toContain("### 1. An index is missing");
  expect(client.file).toContain("Each payment reads the whole table.");
  expect(client.file).toContain("| Pay | 0.0 | 120 | 0.25 |");
  for (const hidden of ["zebra", "pool", text.report.version, run, "http"])
    expect(client.file).not.toContain(hidden);
  // These need the red threads of the board.
  const told = client.file.indexOf("Pay takes twice as long");
  expect(told).toBeGreaterThan(client.file.indexOf("### 1. An index is missing"));
  expect(told).toBeLessThan(client.file.indexOf("Each payment reads"));

  await button(page, words.open).click();
  const ours = await download(page);
  expect(ours.file).toContain(text.report.version);
  expect(ours.file).toContain("Each payment waits for a zebra.");

  const viewer = `client-${email}`;
  manage(["user", "add", viewer], `${password}\n`);
  const { project } = await (await page.request.get(`/api/campaigns/${campaign}`)).json();
  const { workspace } = await (await page.request.get(`/api/projects/${project}`)).json();
  manage(["user", "set-role", viewer, workspace.name, "view"]);
  const context = await browser.newContext({ baseURL: origin });
  const theirs = await context.newPage();
  await logIn(theirs, viewer);
  await theirs.goto(`/campaigns/${campaign}`);
  // A client lands on the board, and never on the campaign page with its button.
  await expect(theirs).toHaveURL(/\/board$/u);
  await expect(button(theirs, words.open)).toHaveCount(0);
  const file = `/api/campaigns/${campaign}/report.md?version=client&timezone=UTC`;
  expect((await theirs.request.get(file)).status()).toBe(404);
  await context.close();
});

test("a run without a tick isn't in the file", async ({ page, email }) => {
  const first = await openRun(page, email);
  const { origin } = new URL(page.url());
  const get = async (path) => (await page.request.get(path)).json();
  const { campaign } = (await get(`/api/runs/${first}`)).run;
  const post = await page.request.post(`/api/campaigns/${campaign}/runs`, {
    data: { name: "Second try", kind: null },
    headers: { Origin: origin },
  });
  const { id: second } = await post.json();
  const start = Date.UTC(2026, 2, 3, 9);
  const measure = async (run, request) => {
    await page.goto(`/runs/${run}`);
    const lines = Array.from(
      { length: 120 },
      (_, at) => `${start + at * 1000},250,${request},T 1-1,true`,
    );
    await choose(page, jtl("load.jtl", lines));
    const result = async () => (await get(`/api/runs/${run}/analysis`)).result;
    await expect.poll(result, { timeout: 60_000 }).toBeTruthy();
  };
  await measure(first, "Pay");
  await measure(second, "Refund");

  await page.goto(`/campaigns/${campaign}`);
  await button(page, words.open).click();
  const ticks = page.getByRole("group", { name: words.runs }).getByRole("checkbox");
  await expect(ticks).toHaveCount(2);
  await expect(ticks.first()).toBeChecked();
  await expect(ticks.last()).toBeChecked();
  await expectAccessible(page);
  await page.getByRole("checkbox", { name: "Second try" }).click();
  await expect(button(page, choices.every)).toHaveAttribute("aria-pressed", "false");
  const one = await download(page);
  expect(one.file).toContain("| Pay | 0.0 | 120 |");
  expect(one.file).not.toContain("Refund");
  expect(one.file).not.toContain("Second try");

  await button(page, words.open).click();
  const both = await download(page);
  expect(both.file).toContain("| Refund | 0.0 | 120 |");

  await button(page, words.open).click();
  await button(page, words.formats.pptx).click();
  await expectAccessible(page);
  const slides = await download(page);
  expect(slides.name).toMatch(/ \(internal\)\.pptx$/u);
  // A zip starts with this.
  expect(slides.file.slice(0, 2)).toBe("PK");
});
