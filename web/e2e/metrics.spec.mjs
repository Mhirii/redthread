/* Metrics from monitoring, under the numbers of a run and on a card. */
import { randomUUID } from "node:crypto";
import { readFileSync } from "node:fs";
import path from "node:path";

import {
  button,
  choose,
  expect,
  expectAccessible,
  fillFrom,
  heading,
  openRun,
  openTab,
  test,
  text,
} from "./fixtures.mjs";

const words = text.results;
const said = text.board.adding.file;
const POOL = "db_pool_active";
const HOUR = 3_600_000;
/** Uploading, reading and analyzing 20,000 rows. */
const WORKED_OUT = { timeout: 60_000 };
const fill = (line, values) => line.replaceAll(/\{(\w+)\}/g, (_, name) => values[name]);
const read = (name) =>
  readFileSync(path.join(process.env.E2E_SCENARIOS, "pool-saturation", name), "utf8");
const file = (name) => ({ name, mimeType: "text/csv", buffer: Buffer.from(read(name)) });
const box = (page) => page.getByRole("region", { name: words.metrics.title, exact: true });
const chart = (page, name) =>
  box(page).getByRole("slider", { name: new RegExp(`^${name} from `, "u") });
const hours = (at) =>
  new Intl.DateTimeFormat("en-GB", {
    timeStyle: "short",
    timeZone: "Africa/Lagos",
  }).format(at);
/** What a chart says at one end. */
const saysAt = async (slider, key) => {
  await slider.press(key);
  return slider.getAttribute("aria-valuetext");
};

// The tool that wrote the metrics is one hour ahead of UTC, and so is whoever sends them.
test.use({ timezoneId: "Africa/Lagos", viewport: { width: 1440, height: 1000 } });

async function openPool(page, email) {
  const run = await openRun(page, email);
  await choose(page, file("results.jtl"), file("metrics.csv"));
  await expect(chart(page, POOL)).toBeVisible(WORKED_OUT);
  return run;
}

test("the connections run out under the chart of the run", async ({ page, email }) => {
  test.slow();
  const run = await openPool(page, email);
  await expect(box(page).getByRole("slider")).toHaveCount(3);
  const expected = JSON.parse(read("expected.json"));
  const start = Date.parse(expected.run.start);
  const { result } = await (await page.request.get(`/api/runs/${run}/analysis`)).json();
  const time = {
    start: result.phases[0].phase.window.start,
    end: result.phases.at(-1).phase.window.end,
  };
  await expect(chart(page, POOL)).toHaveAccessibleName(
    fill(words.metrics.chart, { name: POOL, start: hours(time.start), end: hours(time.end) }),
  );

  const ends = await saysAt(chart(page, POOL), "End");
  expect(ends).toMatch(/ 20$/u);
  const curves = async (from, to) =>
    (await page.request.get(`/api/runs/${run}/metrics?start=${from}&end=${to}`)).json();
  const pool = (await curves(time.start, time.end)).find(({ name }) => name === POOL).points;
  const full = pool.findIndex(([, value]) => value === 20);
  expect(full).toBeGreaterThan(0);
  expect(pool.slice(full).every(([, value]) => value === 20)).toBe(true);
  expect(Math.abs(pool[0][0] - start)).toBeLessThanOrEqual(20_000);
  await expectAccessible(page);

  // The file doesn't say its timezone, and UTC would be an hour later.
  await openTab(page, "files");
  const guess = page.getByRole("listitem").filter({ hasText: "Africa/Lagos" });
  await expect(guess).toContainText(text.guessed.noZone);
  await guess.getByRole("button", { name: text.guessed.useUtcInstead }).click();
  await openTab(page, "happened");
  await expect(page.getByText(fill(words.metrics.outside, { name: "metrics.csv" }))).toBeVisible({
    timeout: 20_000,
  });
  const moved = (await curves(start, start + 2 * HOUR)).find(({ name }) => name === POOL).points;
  expect(moved[0][0] - start).toBe(HOUR);

  // Left out, it is gone at once.
  await openTab(page, "files");
  const row = page.getByRole("listitem").filter({ hasText: "3 curves" });
  await row.getByRole("button", { name: text.files.leaveOut }).click();
  await openTab(page, "happened");
  await expect(box(page)).toHaveCount(0);
});

test("a file from Grafana gives a curve for each host, in one unit", async ({ page, email }) => {
  const run = await openRun(page, email);
  await openTab(page, "files");
  const lines = [
    "sep=,",
    '"Time","host","Heap"',
    "2026-03-03 10:00:00,web-1,512 MiB",
    "2026-03-03 10:00:00,web-2,1.50 GiB",
    "2026-03-03 10:00:10,web-1,1 GiB",
    "2026-03-03 10:00:10,web-2,2 GiB",
  ];
  const buffer = Buffer.from(lines.join("\r\n"));
  await choose(page, { name: "grafana.csv", mimeType: "text/csv", buffer });
  await expect(page.getByText("2 curves. 4 rows.")).toBeVisible({ timeout: 20_000 });
  // The browser is one hour ahead of UTC.
  const start = Date.parse("2026-03-03T09:00:00Z");
  const asked = `/api/runs/${run}/metrics?start=${start}&end=${start + HOUR}`;
  const curves = await (await page.request.get(asked)).json();
  expect(curves.map(({ name, points }) => [name, points])).toEqual([
    [
      "web-1 (MiB)",
      [
        [start, 512],
        [start + 10_000, 1024],
      ],
    ],
    [
      "web-2 (MiB)",
      [
        [start, 1536],
        [start + 10_000, 2048],
      ],
    ],
  ]);
});

test("the metric that moved with the first problem comes first", async ({ page, email }) => {
  test.slow();
  await openRun(page, email);
  const slas = {
    name: "slas.yaml",
    mimeType: "text/plain",
    buffer: Buffer.from(read("slas.yaml")),
  };
  await fillFrom(page, slas);
  await expect(page.getByText(words.sla.filled)).toBeVisible();
  await button(page, words.sla.save).click();
  await choose(page, file("results.jtl"), file("metrics.csv"));
  await expect(chart(page, POOL)).toBeVisible(WORKED_OUT);
  const moved = box(page).getByRole("listitem");
  await expect(moved).toHaveCount(1);
  // 20 is where the pool ends.
  await expect(moved).toHaveText(new RegExp(`^${POOL}: 20, before \\d+ to \\d+$`, "u"));
  await expect(box(page).getByText(words.metrics.byChance)).toBeVisible();
  await expect(box(page).getByRole("slider").first()).toHaveAccessibleName(
    new RegExp(`^${POOL} from `, "u"),
  );
  await expectAccessible(page);
});

test("each file gets a curve, and the others are drawn from a list, by keyboard", async ({
  page,
  email,
}) => {
  test.slow();
  await openRun(page, email);
  const { title, find, none } = words.metrics.more;
  const times = read("metrics.csv")
    .trim()
    .split(/\r?\n/u)
    .slice(1)
    .map((line) => line.split(",")[0]);
  const made = (name, count, curve = name) => {
    const names = Array.from({ length: count }, (_, nth) => `${curve}_${nth + 1}`);
    const rows = times.map((time, row) => [time, ...names.map((_, nth) => row + nth)].join(","));
    const buffer = Buffer.from([["time", ...names].join(","), ...rows].join("\n"));
    return { name: `${name}.csv`, mimeType: "text/csv", buffer };
  };
  await choose(
    page,
    file("results.jtl"),
    made("cpu", 24),
    made("gc", 2),
    made("threads", 5, "server"),
  );
  await Promise.all(
    ["cpu_1", "gc_1", "server_1"].map(async (name) =>
      expect(chart(page, name)).toBeVisible(WORKED_OUT),
    ),
  );
  const charts = box(page).getByRole("slider");
  await expect(charts).toHaveCount(8);
  const summary = box(page).getByText(fill(title.many, { count: "23" }), { exact: true });
  const wanted = box(page).getByRole("button", { name: "cpu_20", exact: true });
  await expect(wanted).toBeHidden();

  await summary.focus();
  await page.keyboard.press("Enter");
  await expect(wanted).toBeVisible();
  await expectAccessible(page);
  const field = box(page).getByLabel(find);
  await field.fill("no such curve");
  await expect(box(page).getByText(none)).toBeVisible();
  // Only the file's name has this word. Three of its curves have a place already.
  await field.fill("Threads");
  const servers = box(page).getByRole("region", { name: "threads.csv" }).getByRole("button");
  await expect(servers).toHaveText(["server_4", "server_5"]);
  await expect(wanted).toBeHidden();
  await field.fill("CPU_2");
  // cpu_20 to cpu_24, because cpu_2 has a place already.
  const found = box(page).getByRole("region", { name: "cpu.csv" }).getByRole("button");
  await expect(found).toHaveCount(5);
  await wanted.press("Enter");
  await expect(charts).toHaveCount(9);
  await expect(charts.last()).toHaveAccessibleName(/^cpu_20 from /u);
  await expect(wanted).toHaveAttribute("aria-pressed", "true");
  await expect(wanted).toBeFocused();
  await expectAccessible(page);
  await wanted.press("Space");
  await expect(charts).toHaveCount(8);
  await expect(wanted).toBeFocused();
});

test("a file without times says so, and the run goes on without it", async ({ page, email }) => {
  await openRun(page, email);
  await openTab(page, "files");
  await choose(page, {
    name: "hosts.csv",
    mimeType: "text/csv",
    buffer: Buffer.from("host,cpu\nweb,12\n"),
  });
  await expect(page.getByText(text.refusals.no_times)).toBeVisible({ timeout: 20_000 });
  await choose(page, { ...file("results.jtl"), name: "results.csv" });
  await expect(page.getByText(text.refusals.jmeter_results)).toBeVisible({ timeout: 20_000 });
});

test("a curve hangs on a card, and in the report", async ({ page, email }) => {
  test.slow();
  const run = await openPool(page, email);
  const { origin } = new URL(page.url());
  const { campaign } = (await (await page.request.get(`/api/runs/${run}`)).json()).run;
  const { result } = await (await page.request.get(`/api/runs/${run}/analysis`)).json();
  const { start } = result.phases[0].phase.window;
  const window = { start: start + 600_000, end: start + 660_000 };
  const [home, id, cause] = [randomUUID(), randomUUID(), randomUUID()];
  const title = "The checkout got slow";
  const add = {
    type: "add_node",
    id,
    home: { problem: home, place: null },
    level: "internal",
    content: {
      title,
      body: "Checkout waits for a connection.",
      by_person: [],
      kind: {
        type: "symptom",
        run,
        time: { window, source: "human" },
        measured: null,
        consequences: [],
      },
    },
  };
  // The report tells what a confirmed cause led to.
  const explained = [
    {
      type: "add_node",
      id: cause,
      home: { problem: home, place: null },
      level: "internal",
      content: {
        title: "The pool is too small",
        body: "It has 20 connections, and all of them are in use.",
        by_person: [],
        kind: { type: "root_cause", runs: [run], confirmed: null, left_out: null },
      },
    },
    {
      type: "add_link",
      id: randomUUID(),
      from: cause,
      to: id,
      level: "internal",
      content: {
        kind: "causes",
        rationale: "",
        rationale_by: { type: "person" },
        side_by: { type: "person" },
      },
    },
    { type: "set_cause", id: cause, confirmed: true },
  ];
  const reply = await page.request.post(`/api/campaigns/${campaign}/board/changes`, {
    data: {
      batch: randomUUID(),
      ops: [
        { type: "add_problem", id: home, name: "Slow checkout", place: null },
        add,
        ...explained,
      ],
    },
    headers: { Origin: origin },
  });
  expect(reply.status(), await reply.text()).toBe(200);

  await page.goto(`/campaigns/${campaign}/board`);
  const card = page.locator(".react-flow .card").filter({ hasText: title });
  await card.click();
  const panel = page.locator(".side-panel");
  // The first tab of a symptom has its measurements, and its files under them.
  await button(panel, said.curve).click();
  await page.getByRole("menuitem", { name: POOL }).click();
  const form = page.getByRole("dialog", { name: fill(said.title, { name: POOL }) });
  await expect(form.locator("svg .line")).toBeVisible();
  await form.getByLabel(said.shows).fill("All connections are in use.");
  await form.getByRole("button", { name: said.add }).click();
  await expect(panel.locator("svg .line")).toBeVisible();
  await expectAccessible(page);

  await page.reload();
  await card.click();
  await expect(panel.locator("svg .line")).toBeVisible();
  await expect(panel).toContainText("All connections are in use.");
  const { nodes } = await page.evaluate(
    (address) =>
      new Promise((resolve) => {
        const source = new EventSource(address);
        source.addEventListener("board", ({ data }) => {
          source.close();
          resolve(JSON.parse(data).board);
        });
      }),
    `/api/campaigns/${campaign}/board`,
  );
  const curve = Object.values(nodes).find(({ content }) => content.title === POOL);
  // Five minutes around the time of the card.
  expect(curve.content.kind.content.source.window).toEqual({
    start: window.start - 300_000,
    end: window.end + 300_000,
  });

  await page.goto(`/campaigns/${campaign}/report`);
  await button(page, text.report.empty.write).click();
  await expect(heading(page, "1. The pool is too small")).toBeVisible();
  const report = page.getByRole("article").getByRole("textbox");
  await report.filter({ hasText: "Checkout waits for a connection." }).click();
  const beside = page.getByRole("complementary", { name: text.report.beside.label });
  await expect(beside.locator("svg .line")).toBeVisible();
});
