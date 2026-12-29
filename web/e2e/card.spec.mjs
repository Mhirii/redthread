/* The opened card, its evidence, the fan, and undo. */
import { expect, expectAccessible, logIn, test, text } from "./fixtures.mjs";

const words = text.board;
const { panel } = words;
const canvas = (page) => page.getByRole("application", { name: words.keys });
const card = (page, title) => page.locator(".react-flow .card").filter({ hasText: title });
const opened = (page, title) => page.getByRole("region", { name: title, exact: true });
const inside = (page) => page.locator(".side-panel");
const press = (page, name) => page.getByRole("button", { name, exact: true });
const level = (page) => page.getByRole("combobox", { name: panel.level.label });
const fan = (page) => page.locator(".fan");
const toast = (page, message) =>
  page.getByRole("region", { name: text.toasts }).getByText(message, { exact: true });

test.use({ viewport: { width: 1440, height: 900 }, contextOptions: { reducedMotion: "reduce" } });

test.beforeEach(async ({ page, email }) => {
  await logIn(page, email);
  await page.goto("/demo/checkout");
  await expect(page.locator(".react-flow .card").first()).toBeVisible();
});

/** By search, which leaves the keyboard on the card. */
async function goTo(page, title) {
  const search = page.getByRole("searchbox", { name: words.find });
  await search.fill(title);
  await search.press("Enter");
  await expect(card(page, title)).toHaveAttribute("data-current", "true");
  await canvas(page).press("Escape");
}

async function openByKey(page, title) {
  await goTo(page, title);
  await canvas(page).press("Enter");
  await expect(inside(page)).toBeVisible();
}

test("a card opens, fans out, changes and is undone without a mouse", async ({ page }) => {
  await openByKey(page, "Locks on the orders table");
  await expect(press(page, panel.confirm)).toBeFocused();
  // Opening it presses nothing.
  await expect(card(page, "Locks on the orders table")).toContainText(words.states.open);

  await page.keyboard.press("Tab");
  await page.keyboard.press("Enter");
  await page.keyboard.press("Escape");
  await expect(press(page, panel.ruleOut)).toBeFocused();
  await page.keyboard.press("Enter");
  const reason = page.getByRole("textbox", { name: panel.reason.label });
  await expect(reason).toBeFocused();
  await page.keyboard.press("Enter");
  await expect(page.getByText(panel.reason.missing)).toBeVisible();
  await page.keyboard.type("Too short to matter");
  await page.keyboard.press("Enter");
  await expect(toast(page, panel.saved.ruledOut)).toBeVisible();
  await expect(card(page, "Locks on the orders table")).toHaveAttribute("data-state", "ruled_out");
  // What was pressed is gone, and the focus is on what took its place.
  await expect(press(page, panel.reopen)).toBeFocused();

  await page.keyboard.press("ControlOrMeta+z");
  await expect(card(page, "Locks on the orders table")).toHaveAttribute("data-state", "open");
  await page.keyboard.press("ControlOrMeta+Shift+z");
  await expect(card(page, "Locks on the orders table")).toHaveAttribute("data-state", "ruled_out");

  await page.keyboard.press("Escape");
  await expect(inside(page)).toHaveCount(0);
  await expect(canvas(page)).toBeFocused();

  await goTo(page, "Connection pool exhausted");
  await page.keyboard.press("f");
  const files = fan(page).getByRole("button");
  await expect(files).toHaveCount(8);
  await expect(files.nth(0)).toBeFocused();
  await page.keyboard.press("ArrowRight");
  await expect(files.nth(1)).toBeFocused();
  await page.keyboard.press("ArrowLeft");
  await page.keyboard.press("ArrowLeft");
  await expect(files.nth(7)).toBeFocused();
  await page.keyboard.press("Escape");
  await expect(fan(page)).toHaveCount(0);
  await expect(canvas(page)).toBeFocused();
  await page.keyboard.press("f");
  await page.keyboard.press("ArrowRight");
  await page.keyboard.press("Enter");
  await expect(opened(page, "Connection pool exhausted")).toBeVisible();
  await expect(inside(page).getByRole("img", { name: /^orders-svc log/ })).toBeVisible();
});

test("opened with the mouse, the focus stays and the board can be used", async ({ page }) => {
  await goTo(page, "Connection pool exhausted");
  await card(page, "Connection pool exhausted").click({ position: { x: 100, y: 40 } });
  await expect(opened(page, "Connection pool exhausted")).toBeVisible();
  await expect(canvas(page)).toBeFocused();
  // It isn't under the panel.
  const [edge, box] = [
    await inside(page).boundingBox(),
    await card(page, "Connection pool exhausted").boundingBox(),
  ];
  expect(box.x + box.width).toBeLessThanOrEqual(edge.x);
  await page.keyboard.press("ArrowLeft");
  await page.keyboard.press("Enter");
  await expect(inside(page)).toHaveCount(1);
  await expect(opened(page, "Connection pool exhausted")).toHaveCount(0);
});

test("a card is only shown to the client once it is checked, after a question", async ({
  page,
}) => {
  await openByKey(page, "Checkout p90");
  await level(page).click();
  // A list that opens belongs to no part of the page.
  await expectAccessible(page, ["region"]);
  await page.getByRole("option", { name: panel.level.client }).click();
  await expect(inside(page).getByText(panel.check.checkFirst, { exact: true })).toBeVisible();
  await expect(page.getByRole("alertdialog")).toHaveCount(0);
  await expect(level(page)).toHaveText(panel.level.internal);

  await press(page, panel.check.done).click();
  await expect(toast(page, panel.saved.checked)).toBeVisible();
  await level(page).click();
  await page.getByRole("option", { name: panel.level.client }).click();
  const question = page.getByRole("alertdialog", { name: panel.publish.title });
  await expect(question).toContainText("30 requests failed after it.");
  await expectAccessible(page);
  await press(page, panel.publish.confirm).click();
  await expect(toast(page, panel.saved.public)).toBeVisible();
  await expect(level(page)).toHaveText(panel.level.client);
  await expect(page.getByRole("button", { name: words.undo, exact: true })).toHaveCount(1);

  // What is changed after that is only seen once it is checked again.
  const body = inside(page).getByRole("textbox", { name: panel.text });
  await body.fill("40 requests failed after it.");
  await body.press("Enter");
  await body.blur();
  await expect(inside(page).getByText(panel.check.changed, { exact: true })).toBeVisible();
  await expectAccessible(page);
  await press(page, panel.check.done).click();
  await expect(inside(page).getByText(panel.check.changed, { exact: true })).toHaveCount(0);

  // An idea has to be confirmed first.
  await page.keyboard.press("Escape");
  await openByKey(page, "Locks on the orders table");
  await level(page).click();
  await page.getByRole("option", { name: panel.level.client }).click();
  await expect(inside(page).getByText(panel.check.confirmFirst, { exact: true })).toBeVisible();
});

test("a title is changed where it stands, and Esc takes back what was typed", async ({ page }) => {
  await openByKey(page, "Locks on the orders table");
  const title = inside(page).getByRole("textbox", { name: panel.title });
  await title.fill("Something else");
  await title.press("Escape");
  await expect(title).toHaveValue("Locks on the orders table");
  await expect(inside(page)).toBeVisible();
  const before = await card(page, "Locks on the orders table").boundingBox();
  await title.fill("Locks on the orders table hold up every checkout that comes after them");
  await title.press("Enter");
  const changed = card(page, "Locks on the orders table hold up every checkout");
  await expect(changed).toBeVisible();
  // It has grown with its text.
  await expect
    .poll(async () => (await changed.boundingBox()).height)
    .toBeGreaterThan(before.height);
  await inside(page).press("Escape");
  await page.getByRole("button", { name: words.undo, exact: true }).first().click();
  await expect(changed).toHaveCount(0);
});

test("every tab works, and none has an accessibility problem", async ({ page }) => {
  await openByKey(page, "Connection pool exhausted");
  await expect(inside(page).getByRole("img", { name: /^Pool in use/ })).toBeVisible();
  await expect(page.getByRole("heading", { name: panel.clock.title })).toBeVisible();
  await expectAccessible(page);
  const time = inside(page).getByRole("slider", { name: panel.clock.time });
  await expect(time).toHaveAttribute("aria-valuetext", /^14:31:\d\d, Pool in use: 50/);
  await time.press("Home");
  await expect(time).toHaveAttribute("aria-valuetext", /^14:21:00, Pool in use: \d\.?\d?,/);

  await page.getByRole("tab", { name: panel.tab.discussion }).click();
  await expectAccessible(page);
  await page.getByRole("textbox", { name: panel.discussion.write }).fill("The index it is.");
  await press(page, panel.discussion.send).click();
  await expect(page.getByRole("tab", { name: `${panel.tab.discussion} 4` })).toBeVisible();
  await page.getByRole("button", { name: "VIII: Database CPU" }).click();
  await expect(inside(page).getByRole("img", { name: /^Database CPU/ })).toBeVisible();

  await page.getByRole("tab", { name: panel.tab.history }).click();
  await expect(page.getByRole("list", { name: panel.history.title })).toContainText(
    panel.history.confirmed,
  );
  await expectAccessible(page);

  await page.getByRole("tab", { name: panel.tab.evidence }).click();
  await inside(page)
    .getByRole("button", { name: /Missing index on orders/ })
    .click();
  await expect(opened(page, "Missing index on orders.customer_id")).toBeVisible();
});

test("resting on a stack fans it out, and leaving folds it", async ({ page }) => {
  await goTo(page, "Checkout p90");
  const stack = card(page, "Checkout p90").locator(".stack");
  await stack.hover();
  await expect(fan(page).getByRole("button")).toHaveCount(3);
  await expect(fan(page)).toContainText("POST /payment");
  // Not by the mouse.
  await expect(canvas(page)).toBeFocused();
  await expectAccessible(page);
  await page.mouse.move(700, 80);
  await page.mouse.move(705, 82);
  await expect(fan(page)).toHaveCount(0);

  // Nor while the board is held.
  await page.mouse.down();
  await stack.hover();
  await page.waitForTimeout(400);
  await expect(fan(page)).toHaveCount(0);
  await page.mouse.up();
});

test("with reduced motion the fan is there at once", async ({ page }) => {
  await goTo(page, "Connection pool exhausted");
  await page.keyboard.press("f");
  const time = await fan(page)
    .getByRole("button")
    .first()
    .evaluate((element) => Number.parseFloat(getComputedStyle(element).animationDuration));
  expect(time).toBeLessThan(0.001);
});

test("nothing typed is lost, and the keys go on where they should", async ({ page }) => {
  await openByKey(page, "Locks on the orders table");
  await page.getByRole("tab", { name: panel.tab.discussion }).click();
  const note = page.getByRole("textbox", { name: panel.discussion.write });
  await note.fill("Half a thought");
  await page.getByRole("tab", { name: panel.tab.history }).click();
  await page.getByRole("tab", { name: panel.tab.discussion }).click();
  await expect(note).toHaveValue("Half a thought");

  const title = page.getByRole("textbox", { name: panel.title });
  await title.fill("Locks on two tables");
  await title.press("Enter");
  await expect(toast(page, panel.saved.title)).toBeVisible();
  await expect(press(page, panel.confirm)).toBeFocused();
  await page.keyboard.press("Escape");
  await expect(inside(page)).toHaveCount(0);
  await expect(canvas(page)).toBeFocused();
});

test("a card out of sight comes back before its files fan out", async ({ page }) => {
  await goTo(page, "Connection pool exhausted");
  await page.mouse.move(600, 500);
  await page.mouse.wheel(4000, 0);
  await canvas(page).press("f");
  await expect(fan(page).getByRole("button").first()).toBeFocused();
  await page.keyboard.press("Escape");
  await expect(fan(page)).toHaveCount(0);
  await expect(canvas(page)).toBeFocused();
});

test("a long text shows three lines until someone writes in it, and the buttons stay in sight", async ({
  page,
}) => {
  await openByKey(page, "Missing index on orders");
  const panelOf = inside(page);
  const body = panelOf.getByRole("textbox", { name: panel.text });
  const more = panelOf.getByRole("button", { name: panel.showAll, exact: true });
  await expect(more).toHaveCount(0);
  const long = `${"Each checkout scans every row and holds its connection. ".repeat(11)}The end.`;
  await body.fill(long);
  await panelOf.getByRole("tab").first().click();
  const less = panelOf.getByRole("button", { name: panel.showLess, exact: true });
  await less.click();
  await expect(more).toBeVisible();
  const high = () => panelOf.locator(".panel-text").evaluate((element) => element.offsetHeight);
  expect(await high()).toBeLessThan(100);
  await expect(press(page, panel.recheck)).toBeInViewport({ ratio: 1 });
  await expect(panelOf.locator(".file").first()).toBeInViewport({ ratio: 1 });
  await expectAccessible(page);
  await more.click();
  expect(await high()).toBeGreaterThan(150);
  await less.click();
  await body.focus();
  expect(await high()).toBeGreaterThan(150);

  // The cards that it is tied to are in sight beside it.
  const right = await panelOf.evaluate((element) => element.getBoundingClientRect().left);
  for (const name of ["Connection pool exhausted", "Add the index"]) {
    // oxlint-disable-next-line no-await-in-loop -- one card after the other
    const box = await card(page, name).boundingBox();
    expect(box?.x).toBeGreaterThanOrEqual(0);
    expect((box?.x ?? 0) + (box?.width ?? 0)).toBeLessThanOrEqual(right);
  }
});
