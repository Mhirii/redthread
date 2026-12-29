/* Reconcile on a real board: a second run, what it changed, and what it suggests. */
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
  openRun,
  test,
  text,
} from "./fixtures.mjs";

const { put, sla } = text.results;
const { reconcile, review } = text.board;
/** Uploading, reading and analyzing 20,000 rows. */
const WORKED_OUT = { timeout: 60_000 };

const file = (scenario, name) => ({
  name,
  mimeType: "text/plain",
  buffer: readFileSync(path.join(process.env.E2E_SCENARIOS, scenario, name)),
});
const cards = (page) => page.locator(".react-flow .card");
const panel = (page) => page.locator(".side-panel");

test.use({ viewport: { width: 1440, height: 900 }, contextOptions: { reducedMotion: "reduce" } });

/** Drops the files of a scenario on the open run. */
async function measure(page, scenario) {
  await choose(page, file(scenario, "results.jtl"), file(scenario, "script.jmx"));
  await expect(page.getByText(put.ready)).toBeVisible(WORKED_OUT);
}

/** A login cascade on the board, then a second run beside it. Ends on the board. */
async function secondRun(page, email, scenario) {
  await openRun(page, email);
  await fillFrom(page, file("login-cascade", "slas.yaml"));
  await expect(page.getByText(sla.filled)).toBeVisible();
  await button(page, sla.save).click();
  await expect(button(page, sla.changeSla)).toBeVisible();
  await measure(page, "login-cascade");
  await button(page, put.button).click();
  await expect(cards(page)).toHaveCount(1);
  await expect(button(page, reconcile.upToDate)).toBeVisible();
  const board = page.url();
  await page.getByRole("link", { name: text.bar.runs, exact: true }).click();
  await button(page, text.runs.new).click();
  await expect(heading(page, "Run 2")).toBeVisible();
  await measure(page, scenario);
  await page.goto(board);
}

async function start(page) {
  await button(page, reconcile.countOne).click();
  await expect(panel(page).getByText("Run 2", { exact: true })).toBeVisible();
  await expectAccessible(page);
  await panel(page).getByRole("button", { name: reconcile.name, exact: true }).click();
}

test("after a clean second run the login is inside its limit", async ({ page, email }) => {
  test.slow();
  await secondRun(page, email, "clean-run");
  const title = await cards(page).locator(".card-title").textContent();
  await start(page);
  const gone = fill(reconcile.facts.goneOne, { card: title });
  await expect(panel(page).getByText(gone)).toBeVisible();
  await expect(button(page, reconcile.countOne)).toHaveCount(0);
  await expect(cards(page)).toHaveCount(1);
  await expectAccessible(page);
});

test("the same problem in a second run is linked once that is accepted", async ({
  page,
  email,
}) => {
  test.slow();
  await secondRun(page, email, "login-cascade");
  await start(page);
  await expect(cards(page)).toHaveCount(2);
  // One step for undo, and it can be brought again.
  await button(page, text.board.undo).click();
  await expect(cards(page)).toHaveCount(1);
  // Also later, when only the server knows what was there.
  await page.reload();
  await button(page, reconcile.waits).click();
  await panel(page).getByRole("button", { name: reconcile.bringAgain }).click();
  await expect(cards(page)).toHaveCount(2);
  const drawn = page.locator(".wires-under [data-line=solid]");
  await expect(drawn).toHaveCount(0);
  await panel(page).getByRole("button", { name: review.accept }).click();
  await expect(panel(page).getByText(reconcile.yes, { exact: true })).toBeVisible();
  await expect(drawn).toHaveCount(1);
});
