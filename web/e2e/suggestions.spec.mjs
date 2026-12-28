/* Deciding on what the AI suggests, asking it something, and Reconcile, all without a mouse. */
import { expect, expectAccessible, logIn, test, text } from "./fixtures.mjs";

const words = text.board;
const { ai, review, reconcile, panel, askToShow } = words;
const canvas = (page) => page.getByRole("application", { name: words.keys });
const card = (page, title) => page.locator(".react-flow .card").filter({ hasText: title });
const press = (page, name) => page.getByRole("button", { name, exact: true });
const toasts = (page) => page.getByRole("region", { name: text.toasts });
const fill = (line, values) => line.replaceAll(/\{(\w+)\}/g, (_, name) => values[name]);
const bar = (page) => page.getByRole("region", { name: review.label, exact: true });
const side = (page) => page.locator(".side-panel");
const PROBLEM = "Search nodes short on CPU";
/** Every step of the demo's AI takes more than a second. */
const WORKING = { timeout: 20_000 };

test.use({ viewport: { width: 1440, height: 900 }, contextOptions: { reducedMotion: "reduce" } });

test.beforeEach(async ({ page, email }) => {
  await logIn(page, email);
  await page.goto("/demo/checkout");
  await expect(page.locator(".react-flow .card").first()).toBeVisible();
});

async function open(page, title) {
  const search = page.getByRole("searchbox", { name: words.find });
  await search.fill(title);
  await search.press("Enter");
  await canvas(page).press("Escape");
  await expect(search).toHaveValue("");
  await page.keyboard.press("Enter");
  await expect(side(page).getByRole("heading", { name: title }).first()).toBeAttached();
}

const tray = (page) => page.getByRole("button", { name: /^AI/ });

async function startReview(page) {
  await tray(page).press("Enter");
  await expectAccessible(page);
  await press(page, ai.review).press("Enter");
  await expect(bar(page)).toBeVisible();
}

const at = (page, number, all) =>
  expect(
    bar(page).getByText(fill(review.place, { at: number, all }), { exact: true }),
  ).toBeVisible();

test("suggestions are reviewed by keys, and one undo brings one back", async ({ page }) => {
  await startReview(page);
  await at(page, 1, 6);
  await expectAccessible(page);
  const title = "31,000 synonyms make every query heavier";
  await expect(bar(page)).toContainText(title);
  await page.keyboard.press("a");
  await expect(toasts(page).getByText(review.accepted, { exact: true })).toBeVisible();
  // Open, and never confirmed.
  await expect(card(page, title)).toContainText(words.states.open);
  await at(page, 2, 6);
  await page.keyboard.press("d");
  await at(page, 3, 6);
  await page.keyboard.press("s");
  await at(page, 4, 6);
  await canvas(page).press("ControlOrMeta+z");
  await at(page, 3, 6);
  await page.keyboard.press("Escape");
  await expect(bar(page)).toHaveCount(0);
  await expect(canvas(page)).toBeFocused();
});

test("no key alone shows something to the client", async ({ page }) => {
  await startReview(page);
  for (const number of [1, 2, 3, 4, 5]) {
    // oxlint-disable-next-line no-await-in-loop -- one after the other, as a person does
    await at(page, number, 6);
    // oxlint-disable-next-line no-await-in-loop -- the same
    await page.keyboard.press("s");
  }
  await at(page, 6, 6);
  for (const part of [askToShow.what, askToShow.why, askToShow.impact, askToShow.hidden]) {
    // oxlint-disable-next-line no-await-in-loop -- four quick looks
    await expect(bar(page).getByText(part, { exact: true })).toBeVisible();
  }
  await expectAccessible(page);
  await page.keyboard.press("a");
  await expect(press(page, askToShow.accept)).toBeFocused();
  await at(page, 6, 6);
  await page.keyboard.press("Enter");
  await expect(toasts(page).getByText(panel.saved.public, { exact: true })).toBeVisible();
  await expect(toasts(page).getByText(fill(review.left, { count: 5 }))).toBeVisible();
  await expect(bar(page)).toHaveCount(0);
  await expect(canvas(page)).toBeFocused();
});

test("pressing Accept again and again never shows anything to the client", async ({ page }) => {
  await startReview(page);
  for (const number of [1, 2, 3, 4]) {
    // oxlint-disable-next-line no-await-in-loop -- one after the other, as a person does
    await at(page, number, 6);
    // oxlint-disable-next-line no-await-in-loop -- the same
    await page.keyboard.press("s");
  }
  await at(page, 5, 6);
  await press(page, new RegExp(`^${review.accept}`)).dblclick();
  await at(page, 6, 6);
  await expect(canvas(page)).toBeFocused();
  await expect(toasts(page).getByText(panel.saved.public, { exact: true })).toHaveCount(0);
});

test("a card opened while reviewing gives the focus back once it is decided on", async ({
  page,
}) => {
  await startReview(page);
  await press(page, review.open).press("Enter");
  await side(page).getByRole("button", { name: review.deny, exact: true }).press("Enter");
  await expect(side(page)).toHaveCount(0);
  await at(page, 2, 6);
  await expect(canvas(page)).toBeFocused();
});

test("someone can say why after a no, and the history keeps it", async ({ page }) => {
  await open(page, "Locks on the orders table");
  await side(page).getByRole("tab", { name: panel.tab.history }).click();
  await expect(side(page).getByText(panel.history.sure.low, { exact: true })).toBeVisible();
  await expectAccessible(page);
  await canvas(page).press("Escape");
  await startReview(page);
  await page.keyboard.press("d");
  await toasts(page).getByRole("button", { name: review.why.say, exact: true }).click();
  await press(page, review.why.save).click();
  await expect(page.getByText(review.why.missing, { exact: true })).toBeVisible();
  await page.getByRole("textbox", { name: review.why.label }).fill("It is fixed");
  await expectAccessible(page);
  await page.keyboard.press("Enter");
  await expect(toasts(page).getByText(review.why.saved, { exact: true })).toBeVisible();
  await expect(canvas(page)).toBeFocused();
  await at(page, 2, 6);
});

test("a suggestion is also decided on in its card", async ({ page }) => {
  await open(page, "31,000 synonyms");
  await side(page).getByRole("button", { name: review.accept, exact: true }).press("Enter");
  await expect(toasts(page).getByText(review.accepted, { exact: true })).toBeVisible();
  await expect(
    side(page).getByRole("button", { name: words.panel.confirm, exact: true }),
  ).toBeVisible();
});

test("a question is answered in its card", async ({ page }) => {
  await open(page, "Which pool size runs in production?");
  await press(page, panel.question.save).press("Enter");
  await expect(side(page).getByText(panel.question.missing, { exact: true })).toBeVisible();
  const answer = page.getByRole("textbox", { name: panel.question.yours });
  await expect(answer).toBeFocused();
  await answer.fill("50, checked in the console");
  await answer.press("ControlOrMeta+Enter");
  await expect(card(page, "Which pool size")).toContainText("50, checked in the console");
  await expectAccessible(page);
});

test("the AI answers with its files, while the board can be used", async ({ page }) => {
  await open(page, PROBLEM);
  await press(page, panel.ask).press("Enter");
  const field = page.getByRole("textbox", { name: panel.discussion.write });
  await expect(field).toBeFocused();
  await page.keyboard.type("Which nodes are they?");
  await press(page, panel.discussion.askAi).press("Enter");
  await expect(card(page, PROBLEM).locator(".card-tag")).toBeVisible();
  await expect(field).toHaveValue("");
  const answer = side(page).getByRole("listitem").last();
  await expect(answer.getByRole("button").first()).toBeVisible(WORKING);
  await expect(card(page, PROBLEM).locator(".card-tag")).toHaveCount(0);
});

test("without an AI a question waits in line, and Stop takes it out", async ({ page }) => {
  await tray(page).press("Enter");
  await press(page, ai.disconnect).press("Enter");
  await expect(page.getByText(ai.without, { exact: true })).toBeVisible();
  await expectAccessible(page);
  await page.keyboard.press("Escape");
  await open(page, PROBLEM);
  await press(page, panel.recheck).press("Enter");
  await expect(toasts(page).getByText(ai.waits, { exact: true })).toBeVisible();
  await press(page, ai.none).press("Enter");
  await expect(page.getByText(ai.inLine, { exact: true })).toBeVisible();
  await press(page, fill(ai.stopJob, { job: fill(ai.recheck, { card: PROBLEM }) })).press("Enter");
  await expect(toasts(page).getByText(ai.stopped, { exact: true })).toBeVisible();
  await expect(page.getByText(ai.nothing, { exact: true })).toBeVisible();
});

test("Reconcile runs, is decided on by keys, and is taken back as a whole", async ({ page }) => {
  await press(page, fill(reconcile.count, { count: 8 })).press("Enter");
  await expect(side(page)).toBeFocused();
  await expectAccessible(page);
  await side(page).getByRole("button", { name: reconcile.name, exact: true }).press("Enter");
  await expect(side(page).getByText(reconcile.keepWorking, { exact: true })).toBeVisible();
  await expectAccessible(page);
  const left = (count) => press(page, fill(reconcile.left, { count }));
  await expect(left(8)).toBeVisible(WORKING);
  await expectAccessible(page);
  await page.keyboard.press("a");
  await expect(left(7)).toBeVisible();
  await page.keyboard.press("d");
  await expect(left(6)).toBeVisible();
  await press(page, fill(reconcile.rest, { count: 6 })).press("Enter");
  const summary = fill(reconcile.summary, { yes: 7, no: 1 });
  await expect(side(page).getByText(summary, { exact: true })).toBeVisible();
  await expect(side(page)).toBeFocused();
  await expectAccessible(page);
  await press(page, reconcile.takeBack).press("Enter");
  await expect(press(page, fill(reconcile.count, { count: 8 }))).toBeVisible();
  await expect(toasts(page).getByText(reconcile.takenBack, { exact: true })).toBeVisible();
  await page.keyboard.press("Escape");
  await expect(side(page)).toHaveCount(0);
});

test("the reviewed card stays in sight when Reconcile adds a problem meanwhile", async ({
  page,
}) => {
  await press(page, fill(reconcile.count, { count: 8 })).press("Enter");
  await side(page).getByRole("button", { name: reconcile.name, exact: true }).press("Enter");
  await expect(press(page, reconcile.running)).toBeVisible();
  await page.keyboard.press("Escape");
  await startReview(page);
  const title = "31,000 synonyms make every query heavier";
  await expect(card(page, title)).toBeInViewport({ ratio: 0.99 });
  const line = fill(reconcile.finished, { count: 8 });
  await expect(toasts(page).getByText(line, { exact: true })).toBeVisible(WORKING);
  await expect(card(page, title)).toBeInViewport({ ratio: 0.99 });
  // Someone who looked elsewhere first comes back.
  await canvas(page).press("ArrowRight");
  await expect(card(page, title)).not.toHaveAttribute("data-current", "true");
  await page.keyboard.press("d");
  await expect(card(page, title)).toHaveAttribute("data-current", "true");
  await at(page, 1, 6);
});

test("undo comes back to the decision, and pressing Enter twice confirms nothing", async ({
  page,
}) => {
  await open(page, PROBLEM);
  await press(page, panel.recheck).press("Enter");
  await expect(side(page).getByRole("button", { name: ai.stop, exact: true })).toBeFocused();
  await page.keyboard.press("Enter");
  await expect(press(page, panel.recheck)).toBeFocused();
  await expect(card(page, PROBLEM)).toContainText(words.states.open);
  await press(page, fill(reconcile.count, { count: 8 })).press("Enter");
  await side(page).getByRole("button", { name: reconcile.name, exact: true }).press("Enter");
  const left = (count) => press(page, fill(reconcile.left, { count }));
  await expect(left(8)).toBeVisible(WORKING);
  const chosen = side(page).locator("button[aria-expanded=true]");
  const first = await chosen.textContent();
  await page.keyboard.press("a");
  await expect(left(7)).toBeVisible();
  await expect(chosen).not.toHaveText(first);
  await page.keyboard.press("ControlOrMeta+z");
  await expect(left(8)).toBeVisible();
  await expect(chosen).toHaveText(first);
});

test("a stopped Reconcile leaves the board alone", async ({ page }) => {
  await press(page, fill(reconcile.count, { count: 8 })).press("Enter");
  await side(page).getByRole("button", { name: reconcile.name, exact: true }).press("Enter");
  await press(page, ai.stop).press("Enter");
  await expect(toasts(page).getByText(ai.stopped, { exact: true })).toBeVisible();
  await expect(press(page, fill(reconcile.count, { count: 8 }))).toBeVisible();
});
