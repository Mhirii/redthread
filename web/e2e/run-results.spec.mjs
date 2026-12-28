/* The numbers of a real run: files of known scenarios, against what their expected files say. */
import { readFileSync } from "node:fs";
import path from "node:path";

import {
  button,
  choose,
  expect,
  expectAccessible,
  fillFrom,
  heading,
  jtl,
  openRun,
  test,
  text,
} from "./fixtures.mjs";

const words = text.results;
const { phases, sla, state, stats } = words;
const BUCKET = 10;
/** Uploading, reading and analyzing 20,000 rows. */
const WORKED_OUT = { timeout: 60_000 };

const read = (scenario, name) =>
  readFileSync(path.join(process.env.E2E_SCENARIOS, scenario, name), "utf8");
const file = (scenario, name) => ({
  name,
  mimeType: "text/plain",
  buffer: Buffer.from(read(scenario, name)),
});
const sample = (name) => ({
  name,
  mimeType: "text/plain",
  buffer: readFileSync(path.resolve(import.meta.dirname, "../../crates/testgen/samples", name)),
});
const expectedOf = (scenario) => JSON.parse(read(scenario, "expected.json"));

const stat = (page, name) =>
  page
    .getByRole("region", { name: words.numbers })
    .locator("dl > div")
    .filter({ has: page.getByText(name, { exact: true }) })
    .getByRole("definition");
const phaseRows = (page) =>
  page.getByRole("table", { name: phases.title }).locator("tbody").getByRole("row");
const bar = (page, name) =>
  page.getByRole("list", { name: sla.actions }).getByRole("listitem").filter({ hasText: name });

/** The limits of the scenario, saved before there is anything to judge. */
async function saveLimits(page, scenario) {
  await fillFrom(page, file(scenario, "slas.yaml"));
  await expect(page.getByText(sla.filled)).toBeVisible();
  await button(page, sla.save).click();
  await expect(button(page, sla.changeSla)).toBeVisible();
}

/** A reload would lose this. */
const markPage = (page) => page.evaluate(() => void (document.body.dataset.stays = "yes"));
const expectNoReload = (page) => expect(page.locator("body[data-stays=yes]")).toHaveCount(1);

/** The requests in a JTL, counted here once more. A few rows of user actions only have the name of
 *  one, without the message. */
function requestsIn(content) {
  const [header, ...lines] = content.trim().split(/\r?\n/u);
  const columns = header.split(",");
  const rows = lines.map((line) => line.split(/,(?=(?:[^"]*"[^"]*")*[^"]*$)/u));
  const inRow = (row, column) => row[columns.indexOf(column)];
  const says = (row) => inRow(row, "responseMessage").includes("Number of samples in transaction");
  const actions = new Set(rows.filter(says).map((row) => inRow(row, "label")));
  const requests = rows.filter((row) => !actions.has(inRow(row, "label")));
  const failed = requests.filter((row) => inRow(row, "success") === "false");
  return { count: requests.length, share: failed.length / requests.length };
}

/** The phases of the expected file, whose edges may be off by 10 s. */
async function expectPhases(page, expected) {
  const rows = phaseRows(page);
  await expect(rows).toHaveCount(expected.phases.length);
  const shown = await rows.evaluateAll((all) =>
    all.map((row) => [...row.children].slice(0, 2).map((cell) => cell.textContent)),
  );
  for (const [index, { kind, start }] of expected.phases.entries()) {
    const [name, from] = shown[index];
    expect(name).toContain(phases.kinds[kind].replace(" {number}", ""));
    const [minutes, seconds] = from.split(":").map(Number);
    const wanted = (Date.parse(start) - Date.parse(expected.run.start)) / 1000;
    expect(Math.abs(minutes * 60 + seconds - wanted)).toBeLessThanOrEqual(BUCKET);
  }
}

test("a login cascade shows the numbers of its expected file", async ({ page, email }) => {
  test.slow();
  const expected = expectedOf("login-cascade");
  await openRun(page, email);
  await saveLimits(page, "login-cascade");
  await choose(page, file("login-cascade", "results.jtl"), file("login-cascade", "script.jmx"));

  const broken = [...new Set(expected.broken_limits.map(({ element }) => element))];
  // Without the script there is no verdict yet, so this is the last of the numbers.
  await expect(stat(page, stats.over)).toHaveText(
    new RegExp(`^${broken.length} of \\d+$`, "u"),
    WORKED_OUT,
  );
  const { count, share } = requestsIn(read("login-cascade", "results.jtl"));
  await expect(stat(page, stats.requests)).toHaveText(count.toLocaleString("en"));
  const percent = (share * 100).toLocaleString("en", { maximumFractionDigits: 1 });
  await expect(stat(page, stats.failed)).toHaveText(`${percent}%`);
  await expectPhases(page, expected);
  await expect(phaseRows(page).first()).not.toContainText(sla.over);
  await expect(phaseRows(page).last()).toContainText(sla.over);

  for (const element of broken) {
    const row = bar(page, element.split(" > ").at(-1));
    // oxlint-disable-next-line no-await-in-loop -- one row after the other
    await expect(row).toContainText(/\d% errors/u);
    // oxlint-disable-next-line no-await-in-loop -- the same
    await expect(row).toContainText(sla.over);
  }
  // Login fails by itself, and the account only because of it.
  const consequences = sla.left.replace("{failed} ", "");
  await expect(bar(page, "T01_Login")).not.toContainText(consequences);
  await expect(bar(page, "T03_My account")).toContainText(consequences);
  await expectAccessible(page);
});

test("a test with three steps shows each of them", async ({ page, email }) => {
  test.slow();
  await openRun(page, email);
  await saveLimits(page, "load-only");
  await choose(page, file("load-only", "results.jtl"), file("load-only", "script.jmx"));
  await expect(stat(page, stats.over)).toHaveText(/^0 of \d+$/u, WORKED_OUT);
  await expectPhases(page, expectedOf("load-only"));
  await expect(stat(page, stats.users)).toHaveText("60");
  for (const name of ["Step 1, 20 users", "Step 2, 40 users", "Step 3, 60 users"]) {
    // oxlint-disable-next-line no-await-in-loop -- one row after the other
    await expect(phaseRows(page).filter({ hasText: name })).toHaveCount(1);
  }
  await expect(page.getByText(phases.sources.plan, { exact: true })).toBeVisible();
  // Edges are only moved on the demo, for now.
  await expect(page.getByText(phases.guessed)).toHaveCount(0);
  await expectAccessible(page);
});

test("the page says that a run is analyzed and that limits are missing, and shows the rest without a reload", async ({
  page,
  email,
}) => {
  test.slow();
  const run = await openRun(page, email);
  await markPage(page);
  // It would be too quick to be seen.
  const answer = `**/api/runs/${run}/analysis`;
  await page.route(answer, (route) => route.fulfill({ json: { state: "waiting", result: null } }));
  await choose(page, file("login-cascade", "results.jtl"), file("login-cascade", "script.jmx"));
  await expect(page.getByText(state.working)).toBeVisible();
  await expect(page.getByText(sla.ask)).toBeVisible();
  await expectAccessible(page);

  await page.unroute(answer);
  await expect(page.getByText(state.noLimits)).toBeVisible(WORKED_OUT);
  await expect(page.getByText(state.working)).toHaveCount(0);
  await expect(stat(page, stats.over)).toHaveText(stats.noSla);
  await expect(phaseRows(page)).toHaveCount(expectedOf("login-cascade").phases.length);
  await expect(heading(page, sla.actions)).toBeVisible();
  await expectAccessible(page);

  await saveLimits(page, "login-cascade");
  await expect(stat(page, stats.over)).toHaveText(/^3 of \d+$/u, WORKED_OUT);
  await expect(page.getByText(state.noLimits)).toHaveCount(0);
  await expectNoReload(page);
});

test("without a script the page says that no limit was checked, until there is one", async ({
  page,
  email,
}) => {
  test.slow();
  await openRun(page, email);
  await saveLimits(page, "login-cascade");
  await markPage(page);
  await choose(page, file("login-cascade", "results.jtl"));
  await expect(page.getByText(state.noScript)).toBeVisible(WORKED_OUT);
  await expect(stat(page, stats.over)).toHaveText(stats.noSla);
  await expect(
    page
      .getByRole("list", { name: sla.labels })
      .getByRole("listitem")
      .filter({ hasText: "T01_Login" }),
  ).toBeVisible();
  await expectAccessible(page);

  await choose(page, file("login-cascade", "script.jmx"));
  await expect(stat(page, stats.over)).toHaveText(/^3 of \d+$/u, WORKED_OUT);
  await expect(page.getByText(state.noScript)).toHaveCount(0);
  await expectNoReload(page);
});

test("an analysis that failed keeps the numbers from before", async ({ page, email }) => {
  const run = await openRun(page, email);
  await choose(page, jtl("few.jtl", ["1772528400000,12,Pay,Buyers 1-1,true"]));
  await expect(stat(page, stats.requests)).toHaveText("1", WORKED_OUT);
  await page.route(`**/api/runs/${run}/analysis`, async (route) => {
    const reply = await route.fetch();
    await route.fulfill({ json: { ...(await reply.json()), state: "failed" } });
  });
  await page.reload();
  await expect(page.getByText(state.failed)).toBeVisible();
  await expect(page.getByText(state.before)).toBeVisible();
  await expect(stat(page, stats.requests)).toHaveText("1");
  await expectAccessible(page);
});

test("results that can't be read give no numbers, and the page says so", async ({
  page,
  email,
}) => {
  await openRun(page, email);
  const good = "1772528400000,12,Pay,Buyers 1-1,true";
  await choose(page, jtl("broken.jtl", [good, "nonsense", good]));
  await expect(page.getByText(state.refused)).toBeVisible(WORKED_OUT);
  await expect(page.getByRole("region", { name: words.numbers })).toHaveCount(0);
  await expectAccessible(page);
});

test("the numbers come after the choice of a script", async ({ page, email }) => {
  await openRun(page, email);
  await markPage(page);
  await choose(page, ...["structure.jmx", "dependencies.jmx", "structure.jtl"].map(sample));
  await expect(page.getByText(state.waitsForScript)).toBeVisible(WORKED_OUT);
  await expect(page.getByRole("region", { name: words.numbers })).toHaveCount(0);
  await page.getByRole("button", { name: /^structure\.jmx, \d+ kB$/u }).click();
  await expect(page.getByRole("region", { name: words.numbers })).toBeVisible(WORKED_OUT);
  await expect(page.getByText(state.waitsForScript)).toHaveCount(0);
  await expectNoReload(page);
});

test("leaving out the only results says so", async ({ page, email }) => {
  await openRun(page, email);
  await choose(page, jtl("few.jtl", ["1772528400000,12,Pay,Buyers 1-1,true"]));
  await expect(stat(page, stats.requests)).toHaveText("1", WORKED_OUT);
  await page.getByRole("button", { name: text.files.leaveOut }).click();
  await expect(page.getByText(state.noResults)).toBeVisible(WORKED_OUT);
  await expect(page.getByText(state.refused)).toHaveCount(0);
  await page.getByRole("button", { name: text.files.useIt }).click();
  await expect(stat(page, stats.requests)).toHaveText("1", WORKED_OUT);
});

const send = async (page, method, url, data) => {
  const headers = { Origin: new URL(page.url()).origin };
  const reply = await page.request.fetch(url, { method, data, headers });
  expect(reply.ok()).toBe(true);
  return reply;
};
const describeRun = (page, run, name, kind) =>
  send(page, "PUT", `/api/runs/${run}`, { name, kind });

/** Another run of the same campaign, with the files of a scenario. */
async function nextRun(page, run, name, scenario, ...more) {
  const { campaign } = (await (await page.request.get(`/api/runs/${run}`)).json()).run;
  const made = await send(page, "POST", `/api/campaigns/${campaign}/runs`, { name, kind: null });
  const { id } = await made.json();
  await page.goto(`/runs/${id}`);
  await expect(heading(page, name)).toBeVisible();
  await choose(page, file(scenario, "results.jtl"), file(scenario, "script.jmx"), ...more);
  return id;
}

/** The first run of a campaign with limits, as its baseline. */
async function openBaseline(page, email) {
  const run = await openRun(page, email);
  await describeRun(page, run, "Clean", "baseline");
  await saveLimits(page, "clean-run");
  await choose(page, file("clean-run", "results.jtl"), file("clean-run", "script.jmx"));
  await expect(stat(page, stats.over)).toHaveText(/^0 of \d+$/u, WORKED_OUT);
  return run;
}

const comparison = (page) => page.getByRole("region", { name: words.against.title });
const isBaseline = (run) => words.against.baseline.replace("{run}", run);

test("a run says what got worse since the baseline, and what makes the comparison weaker", async ({
  page,
  email,
}) => {
  test.slow();
  const clean = await openBaseline(page, email);
  await expect(comparison(page)).toHaveCount(0);

  await nextRun(page, clean, "Slow", "regression");
  await expect(comparison(page)).toContainText(isBaseline("Clean"), WORKED_OUT);
  const { affected } = expectedOf("regression").against_baseline.incidents[0];
  const rows = comparison(page).getByRole("listitem");
  await expect(rows).toHaveCount(affected.length);
  for (const { element } of affected) {
    const row = rows.filter({ hasText: element.split(" > ").at(-1) }).first();
    // oxlint-disable-next-line no-await-in-loop -- one row after the other
    await expect(row).toContainText(phases.kinds.steady);
    // oxlint-disable-next-line no-await-in-loop -- the same
    await expect(row).toContainText(words.against.slower);
  }
  await expect(comparison(page)).not.toContainText(words.against.otherScripts);
  await expectAccessible(page);

  // From two injectors, because one alone has no request with 200 samples in a step.
  const second = read("load-only", "results.jtl").trimEnd().split("\n").slice(0, -1).join("\n");
  const other = {
    ...file("load-only", "results.jtl"),
    name: "second.jtl",
    buffer: Buffer.from(second),
  };
  await nextRun(page, clean, "More users", "load-only", other);
  await expect(comparison(page)).toContainText(words.against.otherScripts, WORKED_OUT);
  await expect(comparison(page)).toContainText(
    words.against.otherLoad.replace("{users}", "120").replace("{before}", "35"),
    WORKED_OUT,
  );
  await expect(comparison(page)).toContainText(/[1-9]\d* of \d+ requests and user actions/u);
  // The clean run has only one level.
  await expect(comparison(page)).toContainText("Climb, up to 80 users; Step 2, 80 users");
  await expect(comparison(page)).toContainText(words.against.same);
  await expectAccessible(page);
});

test("another baseline changes the comparison without a reload", async ({ page, email }) => {
  test.slow();
  const clean = await openBaseline(page, email);
  const slow = await nextRun(page, clean, "Slow", "regression");
  // Leaving the page earlier would stop its upload.
  await expect(comparison(page)).toContainText(isBaseline("Clean"), WORKED_OUT);
  await nextRun(page, clean, "Slow again", "regression");
  await expect(comparison(page)).toContainText(isBaseline("Clean"), WORKED_OUT);
  await expect(comparison(page)).toContainText(words.against.slower);
  await markPage(page);

  // As long as both are one, the first counts.
  await describeRun(page, slow, "Slow", "baseline");
  await describeRun(page, clean, "Clean", "load");
  await expect(comparison(page)).toContainText(isBaseline("Slow"), WORKED_OUT);
  await expect(comparison(page)).toContainText(words.against.same);
  await expectNoReload(page);
});
