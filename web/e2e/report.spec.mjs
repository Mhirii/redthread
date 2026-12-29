/* The report of the demo: written from the board, tied to it, and edited where it stands. */
import { button, expect, expectAccessible, heading, logIn, test, text } from "./fixtures.mjs";
import { fill } from "../src/text/en.ts";
import { counted } from "../src/text/when.ts";

const words = text.report;
const { parts, results, beside } = words;
const board = text.board;
const MISSING = "Missing index on orders.customer_id";
/** Every step of the demo's AI takes more than a second. */
const WORKING = { timeout: 20_000 };

const canvas = (page) => page.getByRole("application", { name: board.keys });
const side = (page) => page.getByRole("complementary", { name: beside.label });
/** Under the outline: whether it is up to date, and what it leaves out. */
const standing = (page) => page.getByRole("region", { name: words.standing.label });
const outline = (page) => page.getByRole("navigation", { name: words.outline });
const said = (page, name) => page.locator(`[data-sentence="${name}"]`);
const field = (page, name) => said(page, name).getByRole("textbox", { name: words.paragraph });
const toBoard = async (page) => {
  await page.getByRole("link", { name: words.back, exact: true }).click();
  await expect(page.locator(".react-flow .card").first()).toBeVisible();
};
const toReport = (page) => page.getByRole("link", { name: words.open, exact: true }).click();

test.use({ viewport: { width: 1440, height: 900 }, contextOptions: { reducedMotion: "reduce" } });

test.beforeEach(async ({ page, email }) => {
  await logIn(page, email);
  await page.goto("/demo/checkout");
  await toReport(page);
  await expect(heading(page, words.empty.title)).toBeVisible();
});

async function write(page) {
  await button(page, words.empty.write).press("Enter");
  await expect(heading(page, "Checkout Q3 performance tests")).toBeVisible();
}

/** By the search field of the board, as someone without a mouse would. */
async function openCard(page, title) {
  const search = page.getByRole("searchbox", { name: board.find });
  await search.fill(title);
  await search.press("Enter");
  await canvas(page).press("Escape");
  await page.keyboard.press("Enter");
  await expect(page.locator(".side-panel").getByRole("heading", { name: title })).toBeAttached();
}

test("a report is written from what is proven, and read by its outline", async ({ page }) => {
  await expectAccessible(page);
  await write(page);
  await expectAccessible(page);
  // Every entry is a stop of the Tab key, also in Safari.
  await outline(page).getByRole("button", { name: parts.summary, exact: true }).focus();
  await page.keyboard.press("Tab");
  await expect(outline(page).getByRole("button", { name: parts.how, exact: true })).toBeFocused();
  const findings = outline(page).getByRole("button", { name: parts.findings, exact: true });
  await findings.press("Enter");
  await expect(findings).toHaveAttribute("aria-current", "true");
  await expect(heading(page, parts.findings)).toBeFocused();
  await expect(heading(page, parts.findings)).toBeInViewport();
  const last = outline(page).getByRole("button", { name: parts.fixes, exact: true });
  await last.press("Enter");
  await expect(last).toHaveAttribute("aria-current", "true");
  await expectAccessible(page);
  // None of what is open, asked or ruled out is on the page, only how much of it there is.
  await expect(page.getByRole("main")).toContainText(MISSING);
  for (const unproven of [
    "Garbage collection pauses",
    "Search nodes short on CPU",
    "Which pool size runs in production?",
    "The same missing index as checkout",
  ]) {
    // oxlint-disable-next-line no-await-in-loop -- four quick looks
    await expect(page.locator("body")).not.toContainText(unproven);
  }
});

test("the results of a run and a scenario are chosen, and the address keeps them", async ({
  page,
}) => {
  await write(page);
  const pick = (group, name) =>
    page.getByRole("group", { name: group }).getByRole("button", { name, exact: true });
  const table = (what) => page.getByRole("table", { name: fill(results.table, { what }) });
  await expect(pick(results.run, "Stress")).toHaveAttribute("aria-pressed", "true");
  await expect(table("Stress").getByRole("row")).toHaveCount(9);
  await expect(page.getByText(results.leftOut, { exact: true })).toBeAttached();
  await pick(results.run, "Peak").click();
  await expect(page.getByText(results.leftOut, { exact: true })).toHaveCount(0);
  await pick(results.scenario, "Buy").click();
  await expect(table("Buy").getByRole("row")).toHaveCount(11);
  await expect(said(page, "4.2.verdict")).toContainText("3 of 9 steps broke a limit");
  await expect(page).toHaveURL(/run=4&scenario=2$/u);
  await expectAccessible(page);
});

test("a source opens its evidence beside the text, and then the board", async ({ page }) => {
  await write(page);
  const name = fill(words.source, { kind: board.kinds.root_cause, name: MISSING });
  const source = said(page, "lead").getByRole("button", { name, exact: true });
  await source.press("Enter");
  const title = side(page).getByRole("heading", { name: MISSING });
  await expect(title).toBeFocused();
  await expect(side(page).getByRole("img", { name: /^Query plan/u })).toBeVisible();
  await expectAccessible(page);
  await button(page, beside.close).press("Enter");
  await expect(source).toBeFocused();
  const step = page.getByRole("main").getByRole("button", { name: "Checkout p90" }).first();
  await step.click();
  await button(page, beside.close).click();
  await expect(step).toBeFocused();
  await source.press("Enter");
  await button(page, beside.openCard).press("Enter");
  await expect(page).toHaveURL(/\/demo\/checkout$/u);
  await expect(page.locator(".side-panel").getByRole("heading", { name: MISSING })).toBeAttached();
});

test("own words stay, and a reopened card marks what rests on it", async ({ page }) => {
  await write(page);
  await field(page, "lead").focus();
  await expect(side(page).getByRole("heading", { name: beside.paragraph })).toBeVisible();
  await page.keyboard.press("ControlOrMeta+a");
  await page.keyboard.type("The shop is too slow at 1,500 users.");
  await page.keyboard.press("Escape");
  await expect(side(page)).toContainText(beside.yours);
  await expect(field(page, "lead")).not.toBeFocused();

  await toBoard(page);
  await openCard(page, MISSING);
  await button(page, board.panel.reopen).press("Enter");
  await expect(page.getByText(board.panel.saved.reopened, { exact: true })).toBeVisible();
  await page.keyboard.press("Escape");
  await toReport(page);
  const mark = fill(words.changed, { card: MISSING });
  await expect(said(page, "lead")).toContainText(mark);
  await expect(page.getByText(words.findings.reopened)).toBeVisible();
  await expect(standing(page)).toContainText(beside.moved);
  await expectAccessible(page);

  await button(page, beside.update).press("Enter");
  await expect(page.getByText(counted(words.saved.own, 1), { exact: true })).toBeVisible();
  await expect(standing(page)).toContainText(beside.upToDate);
  await expect(field(page, "lead")).toHaveText("The shop is too slow at 1,500 users.");
  await expect(
    heading(page, "1. Login stops when the token service runs out of memory"),
  ).toBeVisible();
  // It is still someone's own sentence about a card that changed.
  await field(page, "lead").focus();
  await button(page, beside.stillTrue).press("Enter");
  await expect(said(page, "lead")).not.toContainText(mark);
  await button(page, beside.undo).press("Enter");
  await expect(field(page, "lead")).toContainText("does not handle 1,500 users yet");
});

test("a paragraph left without words gets them back", async ({ page }) => {
  await write(page);
  const how = field(page, "how");
  const before = await how.textContent();
  await how.focus();
  await page.keyboard.press("ControlOrMeta+a");
  await page.keyboard.press("Backspace");
  await page.keyboard.press("Escape");
  await expect(how).toHaveText(before);
});

test("a new run offers an update", async ({ page }) => {
  await write(page);
  await toBoard(page);
  await button(page, board.reconcile.countOne).press("Enter");
  const panel = page.locator(".side-panel");
  await panel.getByRole("button", { name: board.reconcile.name, exact: true }).press("Enter");
  await expect(button(page, fill(board.reconcile.left, { count: 8 }))).toBeVisible(WORKING);
  await toReport(page);
  // The report looks again while the work goes on.
  await expect(standing(page)).toContainText(fill(beside.newRun, { run: "Stress 2" }));
  await expect(standing(page)).toContainText(fill(beside.covers.many, { count: 6, all: 7 }));
  await button(page, words.update).click();
  await expect(page.getByText(counted(words.tests, 7))).toBeVisible();
  // Nobody said yet that a fix was made.
  await expect(heading(page, words.compared.neutral)).toBeVisible();
  // The limits without a cause can still be reached, and closed again.
  await expect(side(page)).toHaveCount(0);
  const limits = standing(page).getByRole("button", { name: /without a cause$/u });
  await limits.press("Enter");
  await expect(side(page)).toContainText("Refund");
  await button(page, beside.close).press("Enter");
  await expect(side(page)).toHaveCount(0);
  await expect(limits).toBeFocused();
  await expectAccessible(page);
});

test("the parts appear one after the other once, and any key shows all of them", async ({
  page,
}) => {
  await page.emulateMedia({ reducedMotion: "no-preference" });
  await button(page, words.empty.write).press("Enter");
  const article = page.locator(".report-page");
  await expect(article).toHaveAttribute("data-appears", "true");
  await page.keyboard.press("Shift");
  await expect(article).not.toHaveAttribute("data-appears");
  const strip = page.getByRole("list", { name: words.strip.label });
  await expect(strip.getByRole("listitem")).toHaveCount(6);
  await expect(strip).toContainText(fill(words.strip.over, { count: 5 }));

  // One that was written before is simply there.
  await toBoard(page);
  await toReport(page);
  await expect(article).toBeVisible();
  await expect(article).not.toHaveAttribute("data-appears");
});
