/* The numbers of a real run: files of known scenarios, against what their expected files say. */
import { readFileSync } from "node:fs";
import path from "node:path";

import { fill } from "../src/text/en.ts";
import {
  button,
  choose,
  expect,
  expectAccessible,
  fillFrom,
  heading,
  jtl,
  openRun,
  openTab,
  test,
  text,
} from "./fixtures.mjs";

const words = text.results;
const { phases, put, sla, state, stats } = words;
/** The title of the table, whichever user action it is about. */
const PHASES = new RegExp(`^${fill(phases.title, { action: "" })}`, "u");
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
  page.getByRole("table", { name: PHASES }).locator("tbody").getByRole("row");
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
  await expect(heading(page, words.clues.title)).toHaveCount(0);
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
  await expect(page.getByText(words.ownFailures.why)).toHaveCount(0);
  await expectAccessible(page);

  // The page of the campaign says the same.
  const bars = page.getByRole("list", { name: sla.actions }).getByRole("listitem");
  const onRun = await bars.allTextContents();
  const over = await stat(page, stats.over).textContent();
  await page.getByRole("link", { name: "Checkout Q3", exact: true }).click();
  const table = page.getByRole("table", { name: text.runs.table.label });
  await expect(table.getByRole("columnheader").last()).toContainText(over);
  await expect(table.getByRole("row").last()).toContainText(`${percent}%`);
  const rows = await table
    .locator("tbody tr")
    .evaluateAll((all) =>
      all
        .slice(0, -1)
        .map((row) => [
          row.querySelector("th").firstChild.textContent,
          row.querySelector("td").textContent.match(/[\d.,]+/u)[0],
        ]),
    );
  // How much the run takes stands above the actions.
  expect(rows.shift()[0]).toBe(text.results.capacity.table.title);
  expect(rows).toHaveLength(onRun.length);
  // The run shows the worst first, and the campaign keeps the order of the script. Each is used once.
  for (const [name, value] of rows) {
    const at = onRun.findIndex((one) => one.startsWith(name) && one.includes(value));
    expect(at, `${name}, ${value} in ${onRun.join(" | ")}`).toBeGreaterThanOrEqual(0);
    onRun.splice(at, 1);
  }
  expect(onRun).toEqual([]);
});

/** Rows with codes, as JMeter writes them. */
const withCodes = (name, lines) => ({
  name,
  mimeType: "text/plain",
  buffer: Buffer.from(
    `timeStamp,elapsed,label,responseCode,responseMessage,threadName,success\n${lines.join("\n")}\n`,
  ),
});
const START = 1_772_528_400_000;

/** Ten minutes with a login each second, as one user after the other does it. */
const logins = (line) =>
  Array.from({ length: 600 }, (_, second) => {
    const { elapsed = 200, code = "200", message = "OK" } = line(second) ?? {};
    const success = code === "200";
    return `${START + second * 1000},${elapsed},Login,${code},${message},Users 1-${(second % 40) + 1},${success}`;
  });

/** Puts what a run found on the board, and opens its only card. The others are only suggested. */
async function openOnlyCard(page, { suggested = 0, title = "Login" } = {}) {
  await expect(page.getByText(put.ready)).toBeVisible(WORKED_OUT);
  // The command names this run, and is the same text that Claude Code takes.
  await page.evaluate(() => {
    navigator.clipboard.writeText = async (copied) => {
      document.body.dataset.copied = copied;
    };
  });
  await button(page, text.claudeCode.copy).click();
  await expect(page.getByText(text.claudeCode.copied)).toBeVisible();
  const run = new URL(page.url()).pathname.split("/").at(-1);
  await expect(page.locator("body")).toHaveAttribute(
    "data-copied",
    new RegExp(`^/redthread:investigate-run Run ${run}, campaign [-0-9a-f]{36}$`, "u"),
  );
  await button(page, put.button).click();
  const card = page.locator(".react-flow .card");
  await expect(card).toHaveCount(1 + suggested);
  const board = text.board;
  const search = page.getByRole("searchbox", { name: board.find });
  await search.fill(title);
  await search.press("Enter");
  const symptom = page.locator('.react-flow .card[data-kind="symptom"]');
  await expect(symptom).toHaveAttribute("data-current", "true");
  const canvas = page.getByRole("application", { name: board.keys });
  await canvas.press("Escape");
  await canvas.press("Enter");
  return { card, panel: page.locator(".side-panel") };
}

test("the card of a login cascade says 500, and opened also 401", async ({ page, email }) => {
  test.slow();
  await openRun(page, email);
  await saveLimits(page, "login-cascade");
  await choose(page, file("login-cascade", "results.jtl"), file("login-cascade", "script.jmx"));
  const { card, panel } = await openOnlyCard(page);
  const { codes } = text.board.panel;
  await expect(card).toContainText(fill(text.board.card.error, { code: "500" }));
  for (const [name, code, message] of [
    [codes.title, "500", "Internal Server Error"],
    [codes.later, "401", "Unauthorized"],
  ]) {
    // With one code there is one line instead of a table.
    const line = panel.getByRole("list", { name }).getByRole("listitem");
    // oxlint-disable-next-line no-await-in-loop -- one box after the other
    await expect(line).toHaveText(new RegExp(`^${code}\\s*${message}\\s*[1-9][\\d,]*$`, "u"));
  }
  await expectAccessible(page);
});

test("a login that gives up after 30 s says so on its card", async ({ page, email }) => {
  test.slow();
  await openRun(page, email);
  await saveLimits(page, "login-cascade");
  const gone = { elapsed: 30_004, code: "504", message: "Gateway Time-out" };
  await choose(
    page,
    withCodes(
      "results.jtl",
      logins((second) => (second >= 300 && second % 2 === 0 ? gone : null)),
    ),
  );
  // The suggestion names the login too.
  const { panel } = await openOnlyCard(page, { suggested: 1, title: "Login fails" });
  const { cutOff } = text.board.panel.codes;
  await expect(panel.getByText(fill(cutOff, { time: "30 s" }))).toBeVisible();
});

test("failures of the load generator itself have a notice", async ({ page, email }) => {
  test.slow();
  const own = {
    elapsed: 1,
    code: "Non HTTP response code: java.net.BindException",
    message: "Non HTTP response message: Address already in use",
  };
  await openRun(page, email);
  await choose(
    page,
    withCodes(
      "results.jtl",
      logins((second) => (second >= 400 && second < 437 ? own : null)),
    ),
  );
  const { ownFailures } = words;
  await expect(page.getByText(fill(ownFailures.many, { count: "37" }))).toBeVisible(WORKED_OUT);
  await expect(page.getByText(ownFailures.why)).toBeVisible();
  await expect(heading(page, fill(phases.title, { action: "Login" }))).toBeVisible();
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
  await expect(page.getByText(phases.drag, { exact: true })).toBeVisible();
  await expectAccessible(page);
});

test("more users who only wait longer are worth a look", async ({ page, email }) => {
  await openRun(page, email);
  await choose(page, file("ceiling", "results.jtl"), file("ceiling", "script.jmx"));
  const { clues, split } = words;
  const box = page.getByRole("region", { name: clues.title });
  await expect(box.getByRole("listitem")).toHaveCount(1, WORKED_OUT);
  await expect(box).toContainText(
    /Stops at about \d+(\.\d)? requests per second, from about 40 users/u,
  );
  await expect(box).toContainText(text.board.panel.history.sure.medium);
  await expect(box).toContainText(clues.hiddenLimit.against);
  const bars = page.getByRole("region", { name: split.title }).getByRole("listitem");
  await expect(bars).toHaveCount(5);
  for (const part of ["connecting", "waiting", "receiving"]) {
    const line = new RegExp(`\\d m?s ${split[part].replace("{time} ", "")}`, "u");
    // oxlint-disable-next-line no-await-in-loop -- one after the other
    await expect(bars.first()).toContainText(line);
  }
  await expectAccessible(page);
});

test("a slow load generator is named without any limits", async ({ page, email }) => {
  await openRun(page, email);
  const files = [file("slow-generator", "results.jtl"), file("slow-generator", "script.jmx")];
  await choose(page, ...files);
  const { shared, title } = words.clues;
  const box = page.getByRole("region", { name: title });
  await expect(box.getByRole("listitem")).toHaveCount(1, WORKED_OUT);
  await expect(box).toContainText(/\d+% of the slow ones came from load generator load-a/u);
  await expect(box).toContainText(text.board.panel.history.sure.high);
  await expect(box).toContainText(shared.against.load_generator);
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

  await openTab(page, "files");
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
  await openTab(page, "files");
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

const { ramp_up: rampUp, steady } = phases.kinds;
const firstEdge = (page) =>
  page.getByRole("slider", {
    name: fill(phases.edge, { before: rampUp, after: steady }),
    exact: true,
  });
const byHand = (page) => page.getByText(phases.byHand, { exact: true });
/** When the second phase starts, such as 2:00. */
const secondStart = (page) => phaseRows(page).nth(1).getByRole("cell").first();

/** A login cascade with its numbers. Login fails from the 10th to the 13th minute, long after the
 *  ramp-up. */
async function openCascade(page, email) {
  const run = await openRun(page, email);
  await saveLimits(page, "login-cascade");
  await choose(page, file("login-cascade", "results.jtl"), file("login-cascade", "script.jmx"));
  await expect(stat(page, stats.over)).toHaveText(/^3 of \d+$/u, WORKED_OUT);
  return run;
}

test("an edge moved by keyboard changes the figures per phase, and stays after a reload and new limits", async ({
  page,
  email,
}) => {
  test.slow();
  const run = await openCascade(page, email);
  await markPage(page);
  const guessed = await secondStart(page).textContent();
  const before = await phaseRows(page).allTextContents();

  // The new result is held back, to see what the page says until then.
  const answer = `**/api/runs/${run}/analysis`;
  const old = await (await page.request.get(`/api/runs/${run}/analysis`)).json();
  let edges = null;
  await page.route(answer, (route) =>
    route.fulfill({ json: edges ? { ...old, state: "waiting", edges } : old }),
  );
  await page.route(`**/api/runs/${run}/phases`, async (route) => {
    // The way back sends none.
    edges = route.request().postDataJSON()?.edges ?? null;
    await route.continue();
  });
  await firstEdge(page).focus();
  await page.keyboard.press("ArrowRight");
  await expect(secondStart(page)).not.toHaveText(guessed);
  for (let press = 0; press < 9; press += 1) {
    // oxlint-disable-next-line no-await-in-loop -- one key after the other
    await page.keyboard.press("PageUp");
  }
  // 10 s and 9 times 100 s.
  const [minutes, seconds] = guessed.split(":").map(Number);
  const moved = minutes * 60 + seconds + 910;
  const start = `${Math.floor(moved / 60)}:${String(moved % 60).padStart(2, "0")}`;
  await expect(secondStart(page)).toHaveText(start);
  await expect(page.getByText(state.again)).toBeVisible();
  await expect(byHand(page)).toBeVisible();
  await expect(phaseRows(page).first()).toHaveText(before[0]);
  await expect(firstEdge(page)).toBeFocused();
  await expectAccessible(page);

  await page.unroute(answer);
  // Now the logins fail during the ramp-up.
  await expect(phaseRows(page).first()).toContainText(sla.over, WORKED_OUT);
  await expect(phaseRows(page).last()).not.toContainText(sla.over);
  await expect(secondStart(page)).toHaveText(start);
  await expectNoReload(page);

  await page.reload();
  await expect(secondStart(page)).toHaveText(start);
  await expect(phaseRows(page).first()).toContainText(sla.over);
  await openTab(page, "files");
  await button(page, sla.changeSla).click();
  const all = page.getByRole("group", { name: sla.all, exact: true });
  await all.getByLabel(sla.fields.p90).fill("1");
  await button(page, sla.save).click();
  await expect(stat(page, stats.over)).not.toHaveText(/^3 of/u, WORKED_OUT);
  await openTab(page, "happened");
  await expect(secondStart(page)).toHaveText(start);
  await expect(byHand(page)).toBeVisible();

  await button(page, phases.back).click();
  await expect(heading(page, phases.whole)).toBeFocused();
  await expect(secondStart(page)).toHaveText(guessed);
  await expect(page.getByText(phases.drag, { exact: true })).toBeVisible();
  await expect(page.getByText(state.again)).toHaveCount(0, WORKED_OUT);
  await expect(secondStart(page)).toHaveText(guessed);
  await expect(byHand(page)).toHaveCount(0);
});

test("an edge of a real run is dragged with the mouse, and only counts for its files", async ({
  page,
  email,
}) => {
  test.slow();
  const run = await openCascade(page, email);
  const guessed = await secondStart(page).textContent();
  let saved = 0;
  page.on("requestfinished", (request) => {
    if (request.method() === "PUT" && request.url().endsWith(`/runs/${run}/phases`)) saved += 1;
  });
  const handle = firstEdge(page).locator("..");
  await handle.scrollIntoViewIfNeeded();
  const box = await handle.boundingBox();
  const [x, y] = [box.x + box.width / 2, box.y + 30];
  await page.mouse.move(x, y);
  await page.mouse.down();
  await page.mouse.move(x + 120, y, { steps: 6 });
  await expect(secondStart(page)).not.toHaveText(guessed);
  expect(saved, "it is saved when it is let go").toBe(0);
  await page.mouse.up();
  await expect(byHand(page)).toBeVisible();
  const moved = await secondStart(page).textContent();
  await expect.poll(() => saved).toBe(1);
  await expect(page.getByText(state.again)).toHaveCount(0, WORKED_OUT);
  await page.reload();
  await expect(secondStart(page)).toHaveText(moved);

  // Away and back again is no move.
  await handle.scrollIntoViewIfNeeded();
  const there = await handle.boundingBox();
  const [at, height] = [there.x + there.width / 2, there.y + 30];
  await page.mouse.move(at, height);
  await page.mouse.down();
  await page.mouse.move(at + 60, height, { steps: 3 });
  await expect(secondStart(page)).not.toHaveText(moved);
  await page.mouse.move(at, height, { steps: 3 });
  await expect(secondStart(page)).toHaveText(moved);
  await page.mouse.up();
  await page.reload();
  await expect(secondStart(page)).toHaveText(moved);
  expect(saved).toBe(1);

  const script = (action) =>
    button(page, fill(text.files.aboutFile, { action, name: "script.jmx" }));
  await openTab(page, "files");
  await script(text.files.leaveOut).click();
  await openTab(page, "happened");
  await expect(page.getByText(phases.setAside)).toBeVisible(WORKED_OUT);
  await expect(byHand(page)).toHaveCount(0);
  await expect(button(page, phases.back)).toBeVisible();
  await expectAccessible(page);
  await openTab(page, "files");
  await script(text.files.useIt).click();
  await openTab(page, "happened");
  await expect(byHand(page)).toBeVisible(WORKED_OUT);
  await expect(secondStart(page)).toHaveText(moved);
});

test("an edge that is refused goes back, and the page says why", async ({ page, email }) => {
  test.slow();
  const run = await openCascade(page, email);
  const guessed = await secondStart(page).textContent();
  await page.route(`**/api/runs/${run}/phases`, (route) =>
    route.fulfill({ status: 409, json: { error: "phases_changed" } }),
  );
  await firstEdge(page).focus();
  await page.keyboard.press("PageUp");
  await expect(page.getByRole("alert")).toHaveText(text.errors.phases_changed);
  await expect(secondStart(page)).toHaveText(guessed);
  await expect(byHand(page)).toHaveCount(0);
  await expectAccessible(page);
});

test("edges close together don't cross, and each says its time", async ({ page, email }) => {
  test.slow();
  const run = await openRun(page, email);
  await saveLimits(page, "load-only");
  await choose(page, file("load-only", "results.jtl"), file("load-only", "script.jmx"));
  await expect(stat(page, stats.over)).toHaveText(/^0 of \d+$/u, WORKED_OUT);
  const edges = page.getByRole("slider", {
    name: new RegExp(`^${phases.edge.split("{")[0]}`, "u"),
  });
  await expect(edges).toHaveCount(5);
  /** What a screen reader hears, such as 14:07:20, in seconds. */
  const at = async (place) => {
    const said = await edges.nth(place).getAttribute("aria-valuetext");
    expect(said).toMatch(/^\d\d:\d\d:\d\d$/u);
    const [hours, minutes, seconds] = said.split(":").map(Number);
    return (hours * 60 + minutes) * 60 + seconds;
  };
  const second = await at(1);

  await edges.nth(0).focus();
  await page.keyboard.press("End");
  await expect.poll(() => at(0)).toBe(second - BUCKET);
  await page.keyboard.press("ArrowRight");
  await edges.nth(1).focus();
  await page.keyboard.press("Home");
  await page.keyboard.press("ArrowRight");
  await expect.poll(() => at(1)).toBe(second + BUCKET);
  expect(await at(0)).toBe(second - BUCKET);

  // Their grips overlap now, and the mouse takes the one it points at.
  const handle = edges.nth(0).locator("..");
  await handle.scrollIntoViewIfNeeded();
  const box = await handle.boundingBox();
  const [x, y] = [box.x + box.width / 2, box.y + 30];
  await page.mouse.move(x, y);
  await page.mouse.down();
  await page.mouse.move(x - 60, y, { steps: 6 });
  await page.mouse.up();
  await expect.poll(() => at(0)).toBeLessThan(second - BUCKET);
  expect(await at(1)).toBe(second + BUCKET);
  const first = await at(0);

  const saved = async () => {
    const reply = await page.request.get(`/api/runs/${run}/analysis`);
    const { edges: kept } = await reply.json();
    return kept && (kept[1] - kept[0]) / 1000;
  };
  await expect.poll(saved).toBe(second + BUCKET - first);
  await page.reload();
  await expect(edges).toHaveCount(5);
  expect([await at(0), await at(1)]).toEqual([first, second + BUCKET]);
  await expectAccessible(page);
});

/** The elapsed time of a request doubles, in rows that `counts` picks by their time. */
function slower(rows, label, counts) {
  const change = (row) => {
    const [at, elapsed, name, ...rest] = row.split(",");
    if (name !== label || !counts(Number(at))) return row;
    return [at, Math.round(Number(elapsed) * 2), name, ...rest].join(",");
  };
  return rows.split("\n").map(change).join("\n");
}

test("a difference that the baseline has on its own may not be real", async ({ page, email }) => {
  test.slow();
  const label = "GET /api/items";
  const rows = read("clean-run", "results.jtl");
  const times = rows
    .split("\n")
    .slice(1, -1)
    .map((row) => Number(row.split(",")[0]));
  // Its median stays that of the first two thirds.
  const late = Math.min(...times) + ((Math.max(...times) - Math.min(...times)) * 2) / 3;
  const made = (counts) => ({
    ...file("clean-run", "results.jtl"),
    buffer: Buffer.from(slower(rows, label, counts)),
  });
  const run = await openRun(page, email);
  await describeRun(page, run, "Restless", "baseline");
  await saveLimits(page, "clean-run");
  await choose(
    page,
    made((at) => at > late),
    file("clean-run", "script.jmx"),
  );
  await expect(stat(page, stats.over)).toHaveText(/^\d+ of \d+$/u, WORKED_OUT);

  const { campaign } = (await (await page.request.get(`/api/runs/${run}`)).json()).run;
  const body = { name: "Slow", kind: null };
  const reply = await send(page, "POST", `/api/campaigns/${campaign}/runs`, body);
  await page.goto(`/runs/${(await reply.json()).id}`);
  await expect(heading(page, "Slow")).toBeVisible();
  await choose(
    page,
    made(() => true),
    file("clean-run", "script.jmx"),
  );
  await expect(comparison(page)).toContainText(/a typical request moved by \d+%/u, WORKED_OUT);
  const row = comparison(page).getByRole("listitem").filter({ hasText: label }).first();
  await expect(row).toContainText(/May not be real: it moved by \d+% within the baseline/u);
  await expectAccessible(page);
});

test("the page says first what went wrong, and marks its time in the chart", async ({
  page,
  email,
}) => {
  test.slow();
  await page.setViewportSize({ width: 1440, height: 900 });
  const run = await openCascade(page, email);
  const { result } = await (await page.request.get(`/api/runs/${run}/analysis`)).json();
  const { incidents } = result.judged.detected;
  expect(incidents.length).toBeGreaterThan(0);
  await expect(page.getByText(/^Login.* when the whole run is counted\.$/u)).toBeInViewport();

  const wrong = page.getByRole("region", { name: words.incidents.title });
  const rows = wrong.getByRole("listitem");
  await expect(rows).toHaveCount(incidents.length);
  await expect(rows.first()).toContainText("Login fails");
  await expect(rows.first()).toContainText("500");
  await expect(rows.first()).toBeInViewport({ ratio: 1 });
  await expect(page.getByRole("region", { name: phases.whole })).toBeInViewport({ ratio: 1 });

  const marked = page.locator("[data-marked]");
  await expect(marked).toHaveCount(0);
  await rows.first().hover();
  const place = await marked.getAttribute("style");
  await page.mouse.move(0, 0);
  await expect(marked).toHaveCount(0);
  await rows.first().getByRole("button").focus();
  await expect(marked).toHaveAttribute("style", place);
  await expectAccessible(page);
});
