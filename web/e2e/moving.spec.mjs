/* Moving, connecting and adding, with the mouse and without it. Each is taken back in one step. */
import { expect, expectAccessible, logIn, test, text } from "./fixtures.mjs";

const words = text.board;
const { adding, connect } = words;
const canvas = (page) => page.getByRole("application", { name: words.keys });
const card = (page, title) => page.locator(".react-flow .card").filter({ hasText: title });
const press = (page, name) => page.getByRole("button", { name, exact: true });
const toasts = (page) => page.getByRole("region", { name: text.toasts });
const fill = (line, values) => line.replaceAll(/\{(\w+)\}/g, (_, name) => values[name]);
/** A toast with a button is a dialog too. */
const formOf = (page) => page.getByRole("dialog").filter({ has: page.locator("form") });
const DRAGGED = 60;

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
  await expect(search).toHaveValue("");
}

/** Beside its name, because the board can move while a problem grows. */
async function inProblem(page, title, name) {
  const box = await card(page, title).boundingBox();
  const head = await page.getByRole("heading", { name }).first().boundingBox();
  return { x: Math.round(box.x - head.x), y: Math.round(box.y - head.y) };
}

async function drag(page, title, by) {
  const { x, y } = await card(page, title).boundingBox();
  await page.mouse.move(x + 100, y + 30);
  await page.mouse.down();
  await page.mouse.move(x + 100 + by.x, y + 30 + by.y, { steps: 6 });
}

async function undo(page) {
  await canvas(page).press("ControlOrMeta+z");
}

/** As if they came from the desktop. */
async function drop(page, on, name, type = "text/plain") {
  await on.evaluate(
    (element, file) => {
      const dataTransfer = new DataTransfer();
      dataTransfer.items.add(new File(["14:31:02 waiting for a lock"], file.name, file));
      for (const event of ["dragover", "drop"]) {
        element.dispatchEvent(
          new DragEvent(event, { bubbles: true, cancelable: true, dataTransfer }),
        );
      }
    },
    { name, type },
  );
}

test("a card is dragged, others make room, and one undo puts it back", async ({ page }) => {
  await goTo(page, "Locks on the orders table");
  const problem = "Checkout is slow";
  const before = await inProblem(page, "Locks on the orders table", problem);
  await drag(page, "Locks on the orders table", { x: DRAGGED, y: 0 });
  await expect(page.locator(".lands")).toBeVisible();
  await page.mouse.up();
  await expect(toasts(page).getByText(words.moved.card, { exact: true })).toBeVisible();
  expect((await inProblem(page, "Locks on the orders table", problem)).x).toBeGreaterThan(before.x);
  // A drag opens nothing.
  await expect(page.locator(".side-panel")).toHaveCount(0);
  await undo(page);
  await expect.poll(() => inProblem(page, "Locks on the orders table", problem)).toEqual(before);
});

test("outside every problem a card goes back, and Esc cancels a drag", async ({ page }) => {
  await goTo(page, "Connection pool exhausted");
  const before = await inProblem(page, "Connection pool exhausted", "Checkout is slow");
  const { x } = await card(page, "Connection pool exhausted").boundingBox();
  await drag(page, "Connection pool exhausted", { x: 0, y: -330 });
  expect(x).toBeGreaterThan(0);
  await page.mouse.up();
  await expect(toasts(page).getByText(words.moved.nowhere, { exact: true })).toBeVisible();
  expect(await inProblem(page, "Connection pool exhausted", "Checkout is slow")).toEqual(before);

  await drag(page, "Connection pool exhausted", { x: DRAGGED, y: 0 });
  await page.keyboard.press("Escape");
  await page.mouse.up();
  expect(await inProblem(page, "Connection pool exhausted", "Checkout is slow")).toEqual(before);
  await expect(page.locator(".side-panel")).toHaveCount(0);
  await expect(press(page, words.tidy.name)).toHaveCount(0);
});

test("a problem is dragged with its cards, and a card into another problem", async ({ page }) => {
  const title = "Locks on the orders table";
  await goTo(page, title);
  const head = page.getByRole("heading", { name: "The test itself" });
  const inside = await inProblem(page, "A listener keeps every response", "The test itself");
  const from = await head.boundingBox();
  await page.mouse.move(from.x + 20, from.y + 10);
  await page.mouse.down();
  await page.mouse.move(from.x + 80, from.y + 70, { steps: 6 });
  // They follow the mouse together, and not only once it is let go.
  expect(await inProblem(page, "A listener keeps every response", "The test itself")).toEqual(
    inside,
  );
  await page.mouse.up();
  await expect(toasts(page).getByText(words.moved.problem, { exact: true })).toBeVisible();
  expect((await head.boundingBox()).x).toBeGreaterThan(from.x);
  expect(await inProblem(page, "A listener keeps every response", "The test itself")).toEqual(
    inside,
  );
  await undo(page);
  await expect.poll(async () => (await head.boundingBox()).x).toBe(from.x);

  const [start, target] = [await card(page, title).boundingBox(), await head.boundingBox()];
  await drag(page, title, { x: 0, y: target.y + 110 - start.y });
  await page.mouse.up();
  await expect(toasts(page).getByText(words.moved.card, { exact: true })).toBeVisible();
  await canvas(page).press("Enter");
  const part = page.getByRole("combobox", { name: words.problem.part });
  await expect(part).toHaveText("The test itself");
  await undo(page);
  await expect(part).toHaveText("Checkout is slow");
});

test("a suggestion stays where it is", async ({ page }) => {
  const title = "31,000 synonyms make every query heavier";
  await goTo(page, title);
  await drag(page, title, { x: DRAGGED, y: 0 });
  await expect(page.locator(".lands")).toHaveCount(0);
  await page.mouse.up();
  await canvas(page).press("Alt+ArrowRight");
  await expect(press(page, words.tidy.name)).toHaveCount(0);
});

test("Alt with an arrow moves a card, and only tidying up moves it back", async ({ page }) => {
  await goTo(page, "Locks on the orders table");
  const problem = "Checkout is slow";
  const title = "Locks on the orders table";
  const before = await inProblem(page, title, problem);
  await page.keyboard.down("Alt");
  for (const _ of [1, 2, 3]) {
    // oxlint-disable-next-line no-await-in-loop -- one key after the other
    await page.keyboard.press("ArrowRight");
  }
  await page.keyboard.up("Alt");
  await expect(toasts(page).getByText(words.moved.card, { exact: true })).toBeVisible();
  const placed = await inProblem(page, title, problem);
  expect(placed.x).toBeGreaterThan(before.x);

  await press(page, words.tidy.name).click();
  expect(await inProblem(page, title, problem)).toEqual(placed);
  await press(page, words.tidy.moveIt).click();
  await expect.poll(() => inProblem(page, title, problem)).toEqual(before);
  await undo(page);
  await expect.poll(() => inProblem(page, title, problem)).toEqual(placed);
});

test("a card is connected by keyboard, with a question when both ways make sense", async ({
  page,
}) => {
  const names = { from: "Locks on the orders table", to: "Connection pool exhausted" };
  await goTo(page, names.from);
  await page.keyboard.press("c");
  await expect(page.getByText(fill(connect.press, { card: names.from }))).toBeVisible();
  await expect(card(page, "Garbage collection pauses")).toHaveAttribute("data-faded", "true");
  // The arrows only stop where it can go.
  await page.keyboard.press("ArrowUp");
  await expect(card(page, names.to)).toHaveAttribute("data-current", "true");
  await page.keyboard.press("Enter");
  const sentence = fill(connect.explains, names);
  const way = page.getByRole("menuitem", { name: sentence });
  await expect(way).toBeFocused();
  await expectAccessible(page);
  await page.keyboard.press("Enter");
  await expect(toasts(page).getByText(sentence)).toBeVisible();
  await undo(page);

  // It is gone, so it can be made again.
  await goTo(page, names.from);
  await page.keyboard.press("c");
  await page.keyboard.press("Escape");
  await expect(page.getByText(fill(connect.press, { card: names.from }))).toHaveCount(0);
});

test("the dot of a card is pulled to another one, or says why not", async ({ page }) => {
  await goTo(page, "Connection pool exhausted");
  const pull = async (to) => {
    const dot = card(page, "Connection pool exhausted").locator("..").locator(".link-dot");
    const from = await dot.boundingBox();
    const box = await card(page, to).boundingBox();
    await page.mouse.move(from.x + 12, from.y + 12);
    await page.mouse.down();
    await page.mouse.move(box.x + 60, box.y + 30, { steps: 6 });
    await page.mouse.up();
  };
  await pull("Which pool size runs in production?");
  await expect(toasts(page).getByText(connect.question)).toBeVisible();
  await pull("Missing index on orders.customer_id");
  await expect(toasts(page).getByText(connect.there)).toBeVisible();
  await pull("Pool raised from 20 to 50");
  const names = { from: "Pool raised from 20 to 50", to: "Connection pool exhausted" };
  await expect(toasts(page).getByText(fill(connect.affects, names))).toBeVisible();
});

test("Enter adds a dropped file, and what was guessed is marked until it is checked", async ({
  page,
}) => {
  const title = "Locks on the orders table";
  await goTo(page, title);
  await drop(page, card(page, title), "waits 2026-09-21 at 16.42.log");
  const form = formOf(page);
  await expect(form).toBeVisible();
  await expect(form.getByLabel(adding.file.time)).toHaveValue("16:42");
  await expect(form.getByText(adding.file.from.file_name)).toBeVisible();
  await expect(form.getByRole("button", { name: adding.file.add })).toBeFocused();
  await expectAccessible(page);
  await page.keyboard.press("Enter");
  await expect(form).toHaveCount(0);
  await expect(card(page, title)).toContainText("2 files");

  await goTo(page, title);
  await page.keyboard.press("Enter");
  await page.locator("[data-file]").last().click();
  await expect(page.getByText(adding.file.guessed)).toBeVisible();
  await expectAccessible(page);
  await press(page, adding.file.right).click();
  await expect(page.locator(".side-panel :focus, .side-panel:focus")).toHaveCount(1);
  await expect(page.getByText(adding.file.guessed)).toHaveCount(0);
  await undo(page);
  await expect(page.getByText(adding.file.guessed)).toBeVisible();
  await undo(page);
  await expect(card(page, title)).toContainText("1 file");
});

test("a pasted screenshot is shown before and after it is added", async ({ page }) => {
  const title = "Locks on the orders table";
  await goTo(page, title);
  await page.keyboard.press("Enter");
  const listed = page.locator("[data-file]");
  await expect(listed.first()).toBeVisible();
  const before = await listed.count();
  await page.evaluate(async () => {
    const sheet = new OffscreenCanvas(40, 20);
    const pen = sheet.getContext("2d");
    pen.fillStyle = "red";
    pen.fillRect(0, 0, 40, 20);
    const files = new DataTransfer();
    files.items.add(new File([await sheet.convertToBlob()], "image.png", { type: "image/png" }));
    const paste = new ClipboardEvent("paste", { bubbles: true, cancelable: true });
    Object.defineProperty(paste, "clipboardData", { value: files });
    document.body.dispatchEvent(paste);
  });
  const picture = page.getByRole("img", {
    name: fill(words.panel.files.picture, { name: adding.file.pasted }),
  });
  /** The colour in its middle, so that an empty one doesn't count. */
  const middle = () =>
    picture.evaluate((sheet) => [...sheet.getContext("2d").getImageData(20, 10, 1, 1).data]);
  await expect.poll(middle).toEqual([255, 0, 0, 255]);
  await page.keyboard.press("Enter");
  // The form closes first, and then the file is on the card.
  await expect(listed).toHaveCount(before + 1);
  await listed.last().click();
  await expect.poll(middle).toEqual([255, 0, 0, 255]);
});

test("a file on the opened card is caught too, and the focus stays there", async ({ page }) => {
  await goTo(page, "Locks on the orders table");
  await page.keyboard.press("Enter");
  await expect(press(page, words.panel.confirm)).toBeFocused();
  await drop(page, page.locator(".side-panel"), "waits.log");
  await expect(formOf(page)).toContainText("Locks on the orders table");
  await page.keyboard.press("Enter");
  await expect(formOf(page)).toHaveCount(0);
  await expect(press(page, words.panel.confirm)).toBeFocused();
});

test("a file against something confirmed asks to check it again", async ({ page }) => {
  const title = "Connection pool exhausted";
  await goTo(page, title);
  await drop(page, card(page, title), "free connections.log");
  await press(page, adding.file.against).click();
  await formOf(page).getByRole("button", { name: adding.file.add }).click();
  await expect(card(page, title)).toContainText(adding.again.title);
  await expect(card(page, title)).toHaveAttribute("data-state", "confirmed");
  await goTo(page, title);
  await page.keyboard.press("Enter");
  await press(page, adding.again.still).click();
  await expect(card(page, title)).toContainText(words.states.confirmed);
});

test("a loose file finds its card by keyboard alone", async ({ page }) => {
  const open = press(page, fill(adding.loose.many, { count: "3" }));
  await open.focus();
  await page.keyboard.press("Enter");
  const tray = page.getByRole("dialog", { name: fill(adding.loose.many, { count: "3" }) });
  await expect(tray).toBeVisible();
  await expectAccessible(page);
  await page.keyboard.press("Escape");
  await expect(open).toBeFocused();
  await page.keyboard.press("Enter");
  await tray.getByRole("button", { name: /^search-nodes/ }).focus();
  await page.keyboard.press("Enter");
  await expect(
    page.getByText(fill(adding.loose.press, { name: "search-nodes.png" })),
  ).toBeVisible();
  await expect(canvas(page)).toBeFocused();
  await page.keyboard.press("/");
  await page.keyboard.type("Search nodes short");
  await page.keyboard.press("Enter");
  await expect(card(page, "Search nodes short on CPU")).toHaveAttribute("data-current", "true");
  await page.keyboard.press("Enter");
  await expect(formOf(page)).toContainText("Search nodes short on CPU");
  await page.keyboard.press("Enter");
  await expect(press(page, fill(adding.loose.many, { count: "2" }))).toBeVisible();
  await undo(page);
  await expect(open).toBeVisible();
});

test("a new card is added by key, and a note starts private", async ({ page }) => {
  await goTo(page, "Locks on the orders table");
  await page.keyboard.press("n");
  const form = formOf(page);
  await expect(form.getByLabel(adding.card.asks.hypothesis)).toBeFocused();
  await page.keyboard.press("Enter");
  await expect(form.getByText(adding.card.missing)).toBeVisible();
  await expectAccessible(page);
  await expect(form.getByRole("combobox", { name: adding.card.run })).toBeVisible();
  await page.keyboard.type("Statistics are old");
  await page.keyboard.press("Enter");
  await expect(card(page, "Statistics are old")).toHaveAttribute("data-current", "true");
  await undo(page);
  await expect(card(page, "Statistics are old")).toHaveCount(0);

  await press(page, adding.card.open).click();
  await press(page, words.kinds.note).click();
  await form.getByLabel(adding.card.asks.note, { exact: true }).fill("Ask about the restart");
  await page.keyboard.press("Enter");
  await expect(card(page, "Ask about the restart")).toHaveAttribute("aria-label", /Private\.$/);
});

test("a problem is renamed and merged from an opened card", async ({ page }) => {
  await goTo(page, "Locks on the orders table");
  await page.keyboard.press("Enter");
  const change = press(page, words.problem.change);
  await change.click();
  const form = formOf(page);
  await form.getByLabel(words.problem.name, { exact: true }).fill("Checkout crawls");
  await expectAccessible(page);
  await page.keyboard.press("Enter");
  await expect(page.getByRole("heading", { name: "Checkout crawls" })).toBeVisible();
  await expect(change).toBeFocused();

  await page.keyboard.press("Enter");
  await form.getByRole("combobox", { name: words.problem.into }).click();
  await page.getByRole("option", { name: "The test itself" }).click();
  await press(page, words.problem.save).click();
  const part = page.getByRole("combobox", { name: words.problem.part });
  await expect(part).toHaveText("The test itself");
  await undo(page);
  await expect(part).toHaveText("Checkout crawls");
});

test("in a small window, nothing lies over the tools of the board", async ({ page }) => {
  await page.setViewportSize({ width: 1024, height: 700 });
  await goTo(page, "Locks on the orders table");
  await page.keyboard.press("Alt+ArrowRight");
  await expect(toasts(page).getByText(words.moved.card, { exact: true })).toBeVisible();
  await page.keyboard.press("0");
  // Each click fails if something else is in the way.
  for (const name of [adding.card.open, words.keysList.open]) {
    // oxlint-disable-next-line no-await-in-loop -- one after the other
    await press(page, name).click({ trial: true });
  }
});
