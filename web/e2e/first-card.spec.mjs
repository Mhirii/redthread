/* From an empty campaign to its first card, without the demo. */
import { readFileSync } from "node:fs";
import path from "node:path";

import {
  button,
  choose,
  expect,
  expectAccessible,
  openRun,
  openTab,
  test,
  text,
} from "./fixtures.mjs";

const { put, sla } = text.results;
const { panel, fan: fanWords, find, keys } = text.board;
const scenario = (what) =>
  readFileSync(path.join(process.env.E2E_SCENARIOS, "login-cascade", what));
const file = (name, buffer) => ({ name, mimeType: "text/plain", buffer });

test.use({ viewport: { width: 1440, height: 900 }, contextOptions: { reducedMotion: "reduce" } });

test("a failed login becomes one card, with the other failures in its stack", async ({
  page,
  email,
}) => {
  const [incident, ...others] = JSON.parse(scenario("expected.json")).incidents;
  expect(others).toEqual([]);

  await openRun(page, email);
  const onBoard = button(page, put.button);
  await expect(onBoard).toBeDisabled();
  await expect(page.getByText(put.missing)).toBeVisible();

  await choose(
    page,
    file("script.jmx", scenario("script.jmx")),
    file("results.jtl", scenario("results.jtl")),
  );
  await expect(page.getByText(put.sla)).toBeVisible({ timeout: 20_000 });
  await expect(onBoard).toBeDisabled();

  await openTab(page, "files");
  await page.getByLabel(sla.fields.average).fill("1000");
  await page.getByLabel(sla.fields.p90).fill("2000");
  await page.getByLabel(sla.fields.failed).fill("1");
  await button(page, sla.save).click();
  await expect(page.getByText(put.ready)).toBeVisible({ timeout: 20_000 });
  await expectAccessible(page);

  await onBoard.press("Enter");
  await expect(page).toHaveURL(/\/campaigns\/[^/]+\/board/u);
  await expect(page.getByText(put.added.one)).toBeVisible();

  const cards = page.locator(".react-flow .card");
  await expect(cards).toHaveCount(1);
  await expect(cards).toContainText("Login fails");
  await expect(cards).toContainText(panel.foundByRedthread);
  const stack = cards.locator(".stack-count");
  await expect(stack).toHaveText(/^\d+ actions$/u);
  const count = Number.parseInt(await stack.innerText(), 10);
  expect(count).toBeGreaterThanOrEqual(incident.consequences.length);

  const search = page.getByRole("searchbox", { name: find });
  await search.fill("Login fails");
  await search.press("Enter");
  await expect(cards).toHaveAttribute("data-current", "true");
  const board = page.getByRole("application", { name: keys });
  await board.press("Escape");
  await board.press("f");
  const fanned = page.locator(".fan").getByRole("button");
  await expect(fanned).toHaveCount(count);
  await expect(fanned.first()).toBeFocused();
  await expect(fanned.first()).toContainText(fanWords.failed);
  await page.keyboard.press("Escape");
  await expect(fanned).toHaveCount(0);

  await board.press("Enter");
  const opened = page.locator(".side-panel");
  await expect(opened).toContainText(panel.foundByRedthread);
  const failed = opened.getByRole("table", { name: panel.failed });
  // Long lists start with a few.
  await opened.getByRole("button", { name: panel.showAll, exact: true }).last().click();
  for (const { element } of incident.consequences) {
    const name = element.split(" > ").at(-1);
    // oxlint-disable-next-line no-await-in-loop -- one row after the other
    await expect(failed.getByRole("rowheader", { name, exact: true }).first()).toBeVisible();
  }
  await expect(failed.getByRole("rowheader")).toHaveCount(count);
  await expect(opened.getByRole("list", { name: panel.affected })).toBeVisible();
  await expect(opened.getByRole("list", { name: panel.phases.title })).toBeVisible();
  await expectAccessible(page);
});
