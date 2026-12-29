// oxlint-disable no-await-in-loop -- one key after the other, as a person presses them
/* What was read from a script and its results, and correcting what was guessed. */
import { readFileSync } from "node:fs";
import path from "node:path";

import { fill } from "../src/text/en.ts";
import {
  button,
  choose,
  expect,
  expectAccessible,
  heading,
  jtl,
  manage,
  openRun,
  openTab,
  test,
  text,
} from "./fixtures.mjs";

const words = text.parsed;
const file = (name, content) => ({ name, mimeType: "text/plain", buffer: Buffer.from(content) });
const scenario = (name, what) => readFileSync(path.join(process.env.E2E_SCENARIOS, name, what));
const tree = (page) => page.getByRole("tree", { name: words.tree.label });
const chosen = (page) => tree(page).getByRole("treeitem", { selected: true });
const details = (page) => page.getByRole("region").filter({ has: page.locator("#step") });
const finding = (page, title) =>
  page
    .getByRole("region", { name: words.findings.title })
    .getByRole("listitem")
    .filter({ hasText: title })
    .first();

/** Drops files on a run, waits until they are read, and opens the page about them. */
async function open(page, email, ...files) {
  const run = await openRun(page, email);
  await choose(page, ...files);
  await openTab(page, "files");
  const links = page.getByRole("link", { name: words.link });
  await expect(links).toHaveCount(files.length, { timeout: 20_000 });
  await links.first().click();
  await expect(heading(page, words.title)).toBeVisible();
  await expect(tree(page)).toBeVisible({ timeout: 20_000 });
  return run;
}

/** Every step of the tree, going through it with the arrow keys. */
async function readTree(page) {
  await tree(page).focus();
  await page.keyboard.press("Home");
  const rows = [];
  const around = [];
  for (;;) {
    const row = chosen(page);
    const id = await row.getAttribute("id");
    if (rows.at(-1)?.id === id) return rows;
    const level = Number(await row.getAttribute("aria-level"));
    const [name, kind, count] = await row
      .locator(":scope > span:not([aria-hidden]) > span, :scope > span:last-child")
      .allInnerTexts();
    around.length = level - 1;
    around.push(name);
    rows.push({
      id,
      name,
      kind,
      path: around.join(" > "),
      count: Number.parseInt(count.replaceAll(",", ""), 10) || 0,
    });
    await page.keyboard.press("ArrowDown");
  }
}

for (const name of ["clean-run", "login-cascade"]) {
  test(`${name}: the page shows what the test did`, async ({ page, email }) => {
    const results = scenario(name, "results.jtl").toString();
    await open(
      page,
      email,
      file("script.jmx", scenario(name, "script.jmx")),
      file("results.jtl", results),
    );
    await expectAccessible(page);
    const rows = await readTree(page);

    // Each name that only one step has, with the rows of that label in the file.
    const [header, ...lines] = results.trim().split(/\r?\n/);
    const at = header.split(",").indexOf("label");
    expect(at).toBeGreaterThan(-1);
    const labels = Map.groupBy(lines, (line) => line.split(",")[at]);
    const known = rows.filter(
      (row) => labels.has(row.name) && rows.filter((one) => one.name === row.name).length === 1,
    );
    expect(known.length).toBeGreaterThan(5);
    for (const row of known)
      expect([row.name, row.count]).toEqual([row.name, labels.get(row.name).length]);

    const paths = rows.map((row) => row.path);
    for (const incident of JSON.parse(scenario("login-cascade", "expected.json")).incidents) {
      const named = [incident.symptom, ...incident.consequences].map((one) => one.element);
      for (const element of [...named, ...incident.must_stay_healthy]) {
        expect(
          paths.some((one) => one === element || one.endsWith(` > ${element}`)),
          element,
        ).toBe(true);
      }
    }

    const written = scenario(name, "script.jmx").toString();
    const transactions = [...written.matchAll(/<TransactionController [^>]*testname="([^"]+)"/gu)];
    const actions = rows.filter((one) => one.kind === words.tree.kinds.transaction);
    expect(actions).toHaveLength(transactions.length);
    await page.keyboard.press("Home");
    while ((await chosen(page).getAttribute("id")) !== actions[0].id) {
      await page.keyboard.press("ArrowDown");
    }
    await expect(details(page)).toContainText(words.step.userAction);

    // The login is what the later requests need.
    await page.keyboard.press("Home");
    while (!(await chosen(page).innerText()).startsWith("POST /api/session")) {
      await page.keyboard.press("ArrowDown");
    }
    const given = details(page).getByRole("list", { name: words.step.gives }).getByRole("listitem");
    await expect(given).toHaveCount(5);
    for (const reader of [
      "GET /api/me",
      "GET /api/orders?status=open&page=1",
      "GET /api/items",
      "POST /api/cart/items",
      "POST /api/orders/${orderId}/confirm",
    ]) {
      const one = given.filter({ has: button(page, reader) });
      await expect(one).toContainText("needs token from POST /api/session");
      await expect(one).toContainText(
        name === "clean-run" ? words.dependency.checks.not_tested : "The results agree",
      );
    }
  });
}

const PLAN = (inside) =>
  `<jmeterTestPlan version="1.2" properties="5.0" jmeter="5.6.3"><hashTree>
<TestPlan testname="Plan"/><hashTree>
<ThreadGroup testname="Group"/><hashTree>${inside}</hashTree></hashTree></hashTree></jmeterTestPlan>`;
const request = (name) => `<HTTPSamplerProxy testname="${name}"/><hashTree/>`;
const row = (label) => `1772528400000,12,${label},Group 1-1,true`;

test("a label is given to a step by hand, and taken back", async ({ page, email }) => {
  const lines = [
    ...["Twin", ...Array.from({ length: 200 }, () => "Alone"), "Old name", "Old name"].map(row),
    "nonsense",
  ];
  await open(
    page,
    email,
    file("script.jmx", PLAN(["Twin", "Twin", "Alone"].map(request).join(""))),
    // The last line stops halfway.
    file("results.jtl", `${jtl("", lines).buffer.toString()}17725284`),
  );
  const { findings } = words;
  await expect(finding(page, "results.jtl: 1 broken line")).toContainText("Lines: 205.");
  await expect(finding(page, "results.jtl ends in the middle of a line")).toBeVisible();
  const missing = finding(page, "optional columns are missing");
  await missing.getByRole("button").click();
  await expect(missing).toContainText("jmeter.save.saveservice.latency=true");
  const guess = finding(page, findings.guesses.one);
  await expect(guess).toContainText(findings.guessesWhy);
  await guess.getByRole("button").click();
  const where = guess.getByText("1 row counted for Twin, step 2.");
  await expect(where).toBeVisible();
  const wide = page.viewportSize();
  await page.setViewportSize({ width: 390, height: 844 });
  // On one line, since the button isn't beside it.
  expect((await where.boundingBox()).height).toBeLessThan(30);
  // Nor do JMeter's settings, which are open further up and have no spaces, stick out of it.
  expect(await page.evaluate(() => document.documentElement.scrollWidth)).toBe(390);
  await page.setViewportSize(wide);
  await expect(tree(page).getByRole("treeitem", { name: "Twin" }).first()).toContainText(
    "1 row, guessed",
  );
  const lost = finding(page, findings.unmatched.one);
  await expect(lost).toContainText("2 rows have no place");
  await lost.getByRole("button", { name: findings.unmatched.one }).focus();
  await page.keyboard.press("Enter");
  await expect(lost).toContainText(findings.reasons.unknown_name);
  await expectAccessible(page);

  // Without the mouse.
  await page
    .getByRole("button", { name: fill(words.choose.about, { label: "Old name" }) })
    .or(page.getByRole("combobox", { name: fill(words.choose.about, { label: "Old name" }) }))
    .focus();
  await page.keyboard.press("Enter");
  const find = page.getByRole("combobox", { name: words.choose.find });
  await expect(find).toBeFocused();
  await expectAccessible(page);
  await page.keyboard.type("Alo");
  await expect(page.getByRole("option")).toHaveCount(1);
  await page.keyboard.press("ArrowDown");
  await page.keyboard.press("Enter");
  const placed = finding(page, findings.chosen.one);
  await expect(placed).toBeVisible({ timeout: 20_000 });
  await expect(lost).toHaveCount(0);
  // The list that held it is gone, so the keyboard goes on from the top of the page.
  await expect(heading(page, words.title)).toBeFocused();

  await placed.getByRole("button").click();
  await button(placed, "Alone").click();
  await expect(page.locator("#step")).toBeFocused();
  await expect(details(page)).toContainText("202 rows of the results came from it.");
  await button(placed, words.takeBack).click();
  await expect(lost).toBeVisible({ timeout: 20_000 });
  await expect(placed).toHaveCount(0);
});

test("a guessed dependency is answered by hand", async ({ page, email }) => {
  await open(page, email, file("script.jmx", scenario("clean-run", "script.jmx")));
  const guess = finding(page, words.findings.dependencies.guessed.one);
  await guess.getByRole("button").click();
  await expect(guess).toContainText("POST /api/cart/items needs cartRef from Set cart reference");
  await button(guess, words.dependency.wrong).click();
  const answered = finding(page, words.findings.dependencies.answered.one);
  await expect(answered).toBeVisible({ timeout: 20_000 });
  await expect(guess).toHaveCount(0);
  await answered.getByRole("button").click();
  await expect(answered).toContainText(words.dependency.said.wrong);
  await expectAccessible(page);
  await button(answered, words.takeBack).click();
  await expect(guess).toBeVisible({ timeout: 20_000 });
});

test("a script with 5,000 steps", async ({ page, email }) => {
  const requests = Array.from({ length: 4_999 }, (_, at) => request(`Request ${at + 1}`));
  await open(page, email, file("script.jmx", PLAN(requests.join(""))));
  const rows = tree(page).getByRole("treeitem");
  await expect(rows.first()).toBeVisible();
  const few = async () => {
    expect(await rows.count()).toBeLessThan(60);
  };
  await few();
  await tree(page).focus();
  await page.keyboard.press("End");
  await expect(chosen(page)).toBeInViewport();
  await expect(chosen(page)).toContainText("Request 4999");
  await expect(details(page)).toContainText("Step 5,000 of 5,000.");
  await few();
  await page.keyboard.press("Home");
  for (let at = 0; at < 60; at += 1) await page.keyboard.press("ArrowDown");
  await expect(chosen(page)).toContainText("Request 60");
  await expect(chosen(page)).toBeInViewport();
  await few();
  // The chosen one stays for a screen reader when someone scrolls away from it.
  await tree(page).evaluate((box) => box.scrollTo(0, box.scrollHeight));
  await expect(rows.last()).toContainText("Request 4999");
  await expect(chosen(page)).toHaveCount(1);
  await page.keyboard.press("Home");
  await page.keyboard.press("ArrowLeft");
  await expect(rows).toHaveCount(1);
  await expect(chosen(page)).toHaveAttribute("aria-expanded", "false");
  await page.keyboard.press("ArrowRight");
  await rows.nth(3).click();
  await expect(chosen(page)).toContainText("Request 3");
  // Closing what is around it chooses that, since the step itself can't be seen any more.
  await rows.first().locator(":scope > [aria-hidden]").click();
  await expect(rows).toHaveCount(1);
  await expect(chosen(page)).toContainText("Group");
});

test("someone with view has no page here", async ({ page, email }) => {
  const run = await openRun(page, email);
  await page.goto(`/runs/${run}/script`);
  await expect(page.getByText(words.none)).toBeVisible();
  await expectAccessible(page);
  const [{ workspace }] = await (await page.request.get("/api/projects")).json();
  manage(["user", "set-role", email, workspace.name, "view"]);
  await page.reload();
  await expect(heading(page, text.notFound.title)).toBeVisible();
});

test("one of many labels is placed, and the keyboard stays in the list", async ({
  page,
  email,
}) => {
  const labels = Array.from({ length: 25 }, (_, at) => `Old ${at + 10}`);
  await open(
    page,
    email,
    file("script.jmx", PLAN(["Twin", "Alone"].map(request).join(""))),
    jtl("results.jtl", labels.map(row)),
  );
  const lost = finding(page, fill(words.findings.unmatched.many, { count: "25" }));
  await lost.getByRole("button").click();
  await button(lost, fill(words.more.many, { count: "5" })).click();
  const inside = lost.getByRole("listitem");
  await expect(inside).toHaveCount(25);
  await expect(inside.nth(20)).toBeFocused();

  await inside.nth(2).getByRole("combobox").click();
  await page.getByRole("option", { name: "Alone" }).click();
  const left = finding(page, fill(words.findings.unmatched.many, { count: "24" }));
  await expect(left).toBeVisible({ timeout: 20_000 });
  await expect(left).toBeFocused();
});

test("a script that can't be used says so, and one without results too", async ({
  page,
  email,
}) => {
  const run = await openRun(page, email);
  await choose(page, file("broken.jmx", "<jmeterTestPlan><hashTree>"));
  await expect(page.getByRole("listitem").filter({ hasText: "broken.jmx" })).toContainText(
    text.files.leaveOut,
    { timeout: 20_000 },
  );
  await expect(page.getByRole("link", { name: words.link })).toHaveCount(0);
  await page.goto(`/runs/${run}/script`);
  await expect(finding(page, fill(words.findings.refused, { name: "broken.jmx" }))).toBeVisible();
  await expect(page.getByText(words.none)).toHaveCount(0);

  await page.goto(`/runs/${run}`);
  await choose(page, file("script.jmx", PLAN(request("Alone"))));
  const link = page.getByRole("link", { name: words.link });
  await expect(link).toBeVisible({ timeout: 20_000 });
  await page
    .getByRole("listitem")
    .filter({ hasText: "broken.jmx" })
    .getByRole("button", { name: text.files.leaveOut })
    .click();
  await link.click();
  await expect(page.getByText(words.findings.noResults)).toBeVisible({ timeout: 20_000 });
});
