/* Every component in every state, on a page of their own. */
import { expect, expectAccessible, test } from "./fixtures.mjs";

const part = (page, name) => page.getByRole("region", { name, exact: true });

const outline = (locator) =>
  locator.evaluate((element) => {
    const { outlineStyle, outlineWidth } = getComputedStyle(element);
    return `${outlineStyle} ${outlineWidth}`;
  });

test.beforeEach(async ({ page }) => {
  await page.goto(process.env.E2E_GALLERY_URL);
  await expect(page.getByRole("heading", { name: "Components", exact: true })).toBeVisible();
});

test("no state has an accessibility problem", async ({ page }) => {
  await expectAccessible(page);
});

// One part at a time, because the rest of the page is checked above.
for (const name of ["Asking", "Reviewing", "Reconcile", "RunResults", "SlaBox", "Symptom"]) {
  test(`every state of ${name} is accessible`, async ({ page }) => {
    const states = part(page, name).getByRole("group").first().getByRole("button");
    for (const state of await states.all()) {
      // oxlint-disable-next-line no-await-in-loop -- one state shows at a time
      await state.click();
      // oxlint-disable-next-line no-await-in-loop -- the same
      await expectAccessible(page, [], `section[aria-label="${name}"]`);
    }
  });
}

test("a control that has the focus shows it", async ({ page }) => {
  // A switch has an input of its own that nobody reaches.
  const controls = page.locator(
    "button:not(:disabled), input:not(:disabled):not([aria-hidden]), textarea, a, [role=switch]:not([data-disabled])",
  );
  const count = await controls.count();
  expect(count).toBeGreaterThan(20);
  // Focus that a script gives counts as the keyboard's once a key was pressed.
  await page.keyboard.press("Tab");
  for (let index = 0; index < count; index += 1) {
    const control = controls.nth(index);
    // oxlint-disable-next-line no-await-in-loop -- only one control has the focus at a time
    await control.focus();
    // oxlint-disable-next-line no-await-in-loop -- only one control has the focus at a time
    expect(await outline(control)).toBe("solid 3px");
  }
});

test("a working button keeps its focus and width, and does nothing", async ({ page }) => {
  const save = part(page, "Working").getByRole("button", { name: "Save it" });
  // Another typeface would have another width.
  await page.evaluate(() => document.fonts.ready.then(() => null));
  const { width } = await save.boundingBox();

  await save.focus();
  await page.keyboard.press("Enter");
  await expect(save).toHaveAttribute("aria-busy", "true");
  await page.keyboard.press("Enter");
  await page.keyboard.press("Space");
  await save.dispatchEvent("click");

  await expect(page.getByText("Started 1 times")).toBeVisible();
  await expect(save).toBeFocused();
  expect((await save.boundingBox()).width).toBe(width);
  await expectAccessible(page);
});

test("an icon button says its name, on hover and on focus", async ({ page }) => {
  const close = part(page, "IconButton").getByRole("button", { name: "Close", exact: true });
  const words = page.getByText("Close", { exact: true });
  await expect(words).toBeHidden();

  await close.hover();
  await expect(words).toBeVisible();
  await expectAccessible(page);
  await page.mouse.move(0, 0);
  await expect(words).toBeHidden();

  await page.keyboard.press("Tab");
  await close.focus();
  await expect(words).toBeVisible();
  await page.keyboard.press("Escape");
  await expect(words).toBeHidden();
  await expect(close).toBeFocused();
});

test("a password can be looked at, and is hidden again when it is sent", async ({ page }) => {
  const passwords = part(page, "Password");
  const field = passwords.getByLabel("Password", { exact: true });
  const eye = passwords.getByRole("button", { name: "Show password" }).first();
  await field.fill("correct horse");
  await expect(field).toHaveAttribute("type", "password");

  await eye.press("Space");
  await expect(eye).toHaveAttribute("aria-pressed", "true");
  await expect(field).toHaveAttribute("type", "text");
  await expect(field).toHaveValue("correct horse");

  await passwords.getByRole("button", { name: "Send" }).click();
  await expect(field).toHaveAttribute("type", "password");
  await expect(eye).toHaveAttribute("aria-pressed", "false");
});

test("a field says what is wrong with it", async ({ page }) => {
  const wrong = part(page, "TextField").getByLabel("P90 limit", { exact: true });
  await expect(wrong).toHaveAttribute("aria-invalid", "true");
  await expect(wrong).toHaveAccessibleDescription("Only a number, in seconds. For example 2");
});

test("a dialog keeps the focus inside, and gives it back", async ({ page }) => {
  const ask = page.getByRole("button", { name: "Ask", exact: true });
  const dialog = page.getByRole("alertdialog");
  await ask.click();
  const keep = dialog.getByRole("button", { name: "Keep it" });
  const revoke = dialog.getByRole("button", { name: "Revoke" });
  await expect(keep).toBeFocused();
  await page.keyboard.press("Tab");
  await expect(revoke).toBeFocused();
  await page.keyboard.press("Tab");
  await expect(keep).toBeFocused();
  await page.keyboard.press("Escape");
  await expect(dialog).toBeHidden();
  await expect(ask).toBeFocused();
});

test("a toast goes by itself, and later when it can be undone", async ({ page }) => {
  const toasts = part(page, "Toast");
  await page.clock.install();
  await toasts.getByRole("button", { name: "It happened" }).click();
  const saved = page.getByText("Answer saved");
  await expect(saved).toBeVisible();
  await expectAccessible(page);
  await page.clock.runFor(2500);
  await expect(saved).toBeHidden();

  await toasts.getByRole("button", { name: "It can be taken back" }).click();
  const ruledOut = page.getByText("Ruled out");
  await expect(ruledOut).toBeVisible();
  await page.clock.runFor(3000);
  await expect(ruledOut).toBeVisible();
  await page.getByRole("button", { name: "Undo" }).click();
  await expect(page.getByText("Undone")).toBeVisible();
});

test("with reduced motion nothing moves", async ({ page }) => {
  await page.emulateMedia({ reducedMotion: "reduce" });
  await page.reload();
  await page.getByRole("button", { name: "Ask", exact: true }).click();
  await expect(page.getByRole("alertdialog")).toBeVisible();
  const moving = await page.evaluate(() =>
    document
      .getAnimations()
      .map((animation) => animation.effect.getComputedTiming())
      .filter(({ activeDuration }) => activeDuration > 1)
      .map(({ activeDuration }) => activeDuration),
  );
  expect(moving).toEqual([]);
});

test("one run is always chosen, and a long row of runs scrolls", async ({ page }) => {
  const runs = page.getByRole("group", { name: "Show run" });
  const all = runs.getByRole("button", { name: "All runs" });
  await all.click();
  await expect(all).toHaveAttribute("aria-pressed", "true");

  await all.press("ArrowRight");
  await page.keyboard.press("Enter");
  await expect(runs.getByRole("button", { name: "Average" })).toHaveAttribute(
    "aria-pressed",
    "true",
  );
  await expect(all).toHaveAttribute("aria-pressed", "false");

  await page.setViewportSize({ width: 900, height: 600 });
  const last = runs.getByRole("button").last();
  await last.focus();
  await expect(last).toBeInViewport({ ratio: 0.99 });
});

test("a search goes to what it found, and Esc empties it", async ({ page }) => {
  const search = page.getByRole("searchbox", { name: "Find a card" });
  await search.fill("index");
  await search.press("Enter");
  await expect(page.getByText("Went to: index")).toBeVisible();
  await search.press("Escape");
  await expect(search).toHaveValue("");
});

test("a menu works by keyboard, and gives the focus back", async ({ page }) => {
  const connect = page.getByRole("button", { name: "Connect" });
  await connect.press("Enter");
  await expect(page.getByRole("menuitem").first()).toBeFocused();
  // An open menu stands outside the page's landmarks, and this check only knows dialogs do.
  await expectAccessible(page, ["region"]);
  await page.keyboard.press("Escape");
  await expect(connect).toBeFocused();

  await connect.press("Enter");
  await expect(page.getByRole("menuitem").first()).toBeFocused();
  await page.keyboard.press("Enter");
  await expect(page.getByText("Linked", { exact: true })).toBeVisible();
});

test("a tray and a form open, take the focus, and give it back", async ({ page }) => {
  const adding = part(page, "Adding");
  for (const name of ["Open the tray", "Open the form"]) {
    const by = adding.getByRole("button", { name });
    // oxlint-disable-next-line no-await-in-loop -- one after the other
    await by.focus();
    // oxlint-disable-next-line no-await-in-loop -- one after the other
    await page.keyboard.press("Enter");
    // oxlint-disable-next-line no-await-in-loop -- one after the other
    await expect(page.getByRole("dialog")).toBeVisible();
    // oxlint-disable-next-line no-await-in-loop -- one after the other
    await expectAccessible(page);
    // oxlint-disable-next-line no-await-in-loop -- one after the other
    await page.keyboard.press("Escape");
    // oxlint-disable-next-line no-await-in-loop -- one after the other
    await expect(by).toBeFocused();
  }
  await adding.getByRole("button", { name: "Open the form" }).click();
  await expect(page.getByRole("button", { name: "Add it" })).toBeFocused();
  await page.keyboard.press("Enter");
  await expect(adding.getByText("Saved: heap-08h.png")).toBeVisible();
});
