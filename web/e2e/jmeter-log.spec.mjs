/* The log of the load generator on the run page, and its problems on the board. */
import { readFileSync } from "node:fs";
import path from "node:path";

import { fill } from "../src/text/en.ts";
import {
  button,
  choose,
  expect,
  expectAccessible,
  fillFrom,
  jtl,
  openRun,
  openTab,
  test,
  text,
} from "./fixtures.mjs";

const words = text.loadGenerator;
const log = (name, lines) => ({
  name,
  mimeType: "text/plain",
  buffer: Buffer.from(`${lines.join("\n")}\n`),
});
const START = "2026-03-02 14:00:02,000 INFO o.a.j.e.StandardJMeterEngine: Running the test!";
const FULL = [
  START,
  "2026-03-02 14:31:07,412 ERROR o.a.j.t.JMeterThread: Uncaught exception in thread Shop 1-12",
  "java.lang.OutOfMemoryError: Java heap space",
  "2026-03-02 14:32:00,000 WARN o.a.j.p.Reader: Can't read /basket?token=abc",
];

test.use({ timezoneId: "Europe/Zurich" });

test("a log says that the load generator ran out of memory, and when", async ({ page, email }) => {
  await openRun(page, email);
  await choose(page, log("jmeter.log", FULL));
  await openTab(page, "happened");
  const box = page.getByRole("region", { name: words.title });
  const problem = box.getByRole("listitem").filter({ hasText: words.kinds.out_of_memory });
  await expect(problem).toContainText(fill(words.once, { time: "14:31:07" }), { timeout: 20_000 });
  await expect(box.getByRole("table")).toContainText("Uncaught exception in thread");
  await expect(box).not.toContainText("abc");
  await expectAccessible(page);

  // The browser is an hour ahead of UTC.
  await openTab(page, "files");
  await button(page, text.guessed.useUtc).click();
  await openTab(page, "happened");
  await expect(problem).toContainText(fill(words.once, { time: "15:31:07" }), { timeout: 20_000 });
});

const clean = (name) => ({
  name,
  mimeType: "text/plain",
  buffer: readFileSync(path.join(process.env.E2E_SCENARIOS, "clean-run", name)),
});

test("a run says first whether its numbers can be used", async ({ page, email }) => {
  test.slow();
  const { trust } = text.results;
  await openRun(page, email);
  await choose(page, clean("results.jtl"), clean("script.jmx"));
  const line = page.getByText(trust.none);
  await expect(line).toBeVisible({ timeout: 40_000 });
  await line.click();
  await expect(page.getByText(trust.unchecked.log)).toBeVisible();
  await expectAccessible(page);

  // The log comes after the results.
  await choose(page, log("jmeter.log", FULL));
  await expect(
    page.getByText(fill(trust.dont, { why: trust.log.out_of_memory }), { exact: false }),
  ).toBeVisible({ timeout: 20_000 });
  await expect(page.getByText(trust.unchecked.log)).toHaveCount(0);
  await expectAccessible(page);
  await button(page, trust.toLog).press("Enter");
  await expect(page.getByRole("heading", { name: words.title })).toBeFocused();
  await expect(page.getByRole("region", { name: words.title })).toBeInViewport();
});

test("a log without trouble says so, and another file is refused", async ({ page, email }) => {
  await openRun(page, email);
  await choose(page, log("jmeter.log", [START]), log("app.log", ["Started in 3 s"]));
  await openTab(page, "happened");
  await expect(page.getByText(words.nothing)).toBeVisible({ timeout: 20_000 });
  await openTab(page, "files");
  await expect(page.getByText(text.refusals.not_a_log)).toBeVisible({ timeout: 20_000 });
  // Results come later, and are read as always.
  await choose(page, jtl("results.jtl", ["1772528400000,12,Pay,Buyers 1-1,true"]));
  await expect(page.getByText("1 request. CSV, comma, with header.")).toBeVisible({
    timeout: 20_000,
  });
});

const { put, sla } = text.results;
const scenario = (name) => ({
  name,
  mimeType: "text/plain",
  buffer: readFileSync(path.join(process.env.E2E_SCENARIOS, "login-cascade", name)),
});
const OUT_OF_MEMORY = text.incidents.outOfMemory;

/** Opens the card of the failed login, on a board that also has one for the log. */
async function openLogin(page, email, clock) {
  await openRun(page, email);
  await fillFrom(page, scenario("slas.yaml"));
  await expect(page.getByText(sla.filled)).toBeVisible();
  await button(page, sla.save).click();
  await expect(button(page, sla.changeSla)).toBeVisible();
  const lines = [
    "2026-03-03 09:00:00,000 INFO o.a.j.e.StandardJMeterEngine: Running the test!",
    `2026-03-03 ${clock},000 ERROR o.a.j.JMeter: Uncaught exception in thread 1-12`,
    "java.lang.OutOfMemoryError: Java heap space",
  ];
  await choose(page, scenario("results.jtl"), scenario("script.jmx"), log("jmeter.log", lines));
  // The times of the results are in UTC.
  await expect(page.getByText(put.ready)).toBeVisible({ timeout: 60_000 });
  await openTab(page, "files");
  await button(page, text.guessed.useUtc).click();
  // It is read again.
  await expect(button(page, text.guessed.useUtc)).toHaveCount(0);
  await expect(page.getByText(put.ready)).toBeVisible({ timeout: 60_000 });
  await button(page, put.button).click();
  const cards = page.locator(".react-flow .card");
  await expect(cards).toHaveCount(2);
  await cards.filter({ hasNotText: OUT_OF_MEMORY }).click();
}

test("a card names what the load generator had at the same time", async ({ page, email }) => {
  test.slow();
  await openLogin(page, email, "09:11:00");
  const panel = page.locator(".side-panel");
  await expect(panel.getByText(text.board.panel.atOnce.title)).toBeVisible();
  await expectAccessible(page);
  await panel.getByRole("button", { name: OUT_OF_MEMORY }).click();
  await expect(panel.getByRole("heading", { name: OUT_OF_MEMORY })).toBeVisible();
  // A long line is cut.
  const red = panel.locator("text.wrong").filter({ hasText: "java.lang.OutOfMemoryError" });
  await expect(red).toBeVisible();
  await expect(panel.getByText(text.board.panel.atOnce.title)).toHaveCount(0);
});

test("a card says nothing of what the load generator had later", async ({ page, email }) => {
  test.slow();
  await openLogin(page, email, "12:00:00");
  const panel = page.locator(".side-panel");
  await expect(panel.getByRole("heading").first()).toBeVisible();
  await expect(panel.getByText(text.board.panel.atOnce.title)).toHaveCount(0);
});
