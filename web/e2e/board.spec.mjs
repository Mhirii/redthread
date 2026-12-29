/* The board, on the two demo boards. */
import {
  button,
  expect,
  expectAccessible,
  heading,
  logIn,
  openSessions,
  test,
  text,
} from "./fixtures.mjs";

const words = text.board;
const canvas = (page) => page.getByRole("application", { name: words.keys });
const cards = (page) => page.locator(".react-flow .card");
const faded = (page) => page.locator(".react-flow .card[data-faded]");
const current = (page) => page.locator(".react-flow .card[data-current]");

test.use({ viewport: { width: 1440, height: 900 }, contextOptions: { reducedMotion: "reduce" } });

async function open(page, email, demo) {
  await logIn(page, email);
  await page.goto(`/demo/${demo}`);
  await expect(cards(page).first()).toBeVisible();
}

const zoomNow = (page) =>
  page
    .locator(".react-flow__viewport")
    .evaluate((element) => new DOMMatrix(getComputedStyle(element).transform).a);

/** By the wheel of a mouse, which can stop anywhere. */
async function zoomTo(page, zoom) {
  // A wheel that turns on without a pause belongs to the movement before it.
  await page.waitForTimeout(250);
  const far = -Math.log(zoom / (await zoomNow(page))) / 0.0016;
  await canvas(page).hover();
  await page.mouse.wheel(0, far);
  await expect.poll(() => zoomNow(page)).toBeCloseTo(zoom, 2);
}

/** What stands in the way of something else, or out of its card. */
const overlaps = (page) =>
  page.locator(".board").evaluate((board) => {
    const shown = (selector, inside = board) =>
      [...inside.querySelectorAll(selector)].filter(
        (element) => element.getClientRects().length > 0,
      );
    // Half a pixel is rounding.
    // oxlint-disable-next-line unicorn/consistent-function-scoping -- only what stands in here reaches the browser
    const meet = (one, other) => {
      const a = one.getBoundingClientRect();
      const b = other.getBoundingClientRect();
      return (
        Math.min(a.right, b.right) - Math.max(a.left, b.left) > 0.5 &&
        Math.min(a.bottom, b.bottom) - Math.max(a.top, b.top) > 0.5
      );
    };
    const found = [];
    const apart = (elements) => {
      for (const [index, one] of elements.entries()) {
        for (const other of elements.slice(index + 1)) {
          // Files lie half under their own card.
          if (!one.contains(other) && meet(one, other))
            found.push(`${one.textContent} / ${other.textContent}`);
        }
      }
    };
    const all = shown(".card");
    apart([...all, ...shown(".stack"), ...shown(".problem-name, .problem-line")]);
    for (const card of all) {
      const parts = shown(
        ":scope > :is(.card-top, .card-value, .card-title, .card-line, .card-body, .card-foot), .card-short > *",
        card,
      );
      apart(parts);
      const { bottom, right } = card.getBoundingClientRect();
      for (const part of parts) {
        const box = part.getBoundingClientRect();
        if (box.bottom > bottom + 0.5 || box.right > right + 0.5) found.push(part.textContent);
      }
      const seal = card.querySelector(".card-seal");
      const body = card.querySelector(".card-body");
      if (seal && body && meet(seal, body)) found.push(`seal / ${body.textContent}`);
    }
    for (const name of shown(".problem-name, .problem-line")) {
      const problem = name.closest(".problem").getBoundingClientRect();
      const box = name.getBoundingClientRect();
      if (box.right > problem.right + 0.5 || box.bottom > problem.bottom + 0.5) {
        found.push(name.textContent);
      }
    }
    return { checked: all.length, found };
  });

test("the demo board opens from the You page, and has no accessibility problem", async ({
  page,
  email,
}) => {
  const scripts = [];
  page.on("response", (response) => {
    if (response.url().endsWith(".js")) scripts.push(response);
  });
  const withReactFlow = async () => {
    const bodies = await Promise.all(scripts.map((script) => script.text()));
    return bodies.filter((body) => body.includes("react-flow__viewport")).length;
  };
  await logIn(page, email);
  // The board's libraries come with the board.
  expect(await withReactFlow()).toBe(0);

  await openSessions(page);
  await page.getByRole("link", { name: words.demoLink, exact: true }).click();
  await expect(heading(page, "Checkout Q3")).toBeVisible();
  await expect(cards(page)).toHaveCount(63);
  expect(await withReactFlow()).toBe(1);
  await expect(page).toHaveTitle(words.tab.replace("{name}", "Checkout Q3"));
  await expectAccessible(page);

  await canvas(page).focus();
  await page.keyboard.press("ArrowRight");
  for (const zoom of [0.5, 0.9]) {
    // oxlint-disable-next-line no-await-in-loop -- one zoom after another
    await zoomTo(page, zoom);
    // oxlint-disable-next-line no-await-in-loop -- one zoom after another
    await expectAccessible(page);
  }
});

test("a board that doesn't exist says so", async ({ page }) => {
  await page.goto("/demo/nothing");
  await expect(heading(page, text.notFound.title)).toBeVisible();
});

for (const zoom of [1, 0.62, 0.48, 0.34]) {
  test(`with forty problems, nothing overlaps at ${zoom * 100}%`, async ({ page, email }) => {
    test.slow();
    await open(page, email, "incidents");
    await canvas(page).focus();
    await page.keyboard.press("PageDown");
    await zoomTo(page, zoom);
    const visited = new Set();
    for (let index = 0; index < 40; index += 1) {
      // oxlint-disable-next-line no-await-in-loop -- the board goes from one problem to the next
      await page.keyboard.press("PageDown");
      // oxlint-disable-next-line no-await-in-loop -- the board goes from one problem to the next
      const result = await overlaps(page);
      expect(result.found).toEqual([]);
      expect(result.checked).toBeGreaterThan(0);
      // oxlint-disable-next-line no-await-in-loop -- the board goes from one problem to the next
      visited.add(await current(page).getAttribute("id"));
    }
    expect(visited.size).toBe(40);
  });
}

test("with forty problems, nothing overlaps at 20, 10 and 5%", async ({ page, email }) => {
  await open(page, email, "incidents");
  for (const zoom of [0.2, 0.1, 0.05]) {
    // oxlint-disable-next-line no-await-in-loop -- one zoom after another
    await zoomTo(page, zoom);
    // oxlint-disable-next-line no-await-in-loop -- one zoom after another
    expect(await overlaps(page)).toEqual({ checked: 200, found: [] });
  }
});

test("only the cards in view are drawn", async ({ page, email }) => {
  await open(page, email, "incidents");
  await expect(cards(page)).toHaveCount(200);
  await zoomTo(page, 1);
  await expect.poll(() => cards(page).count()).toBeLessThan(20);
});

test("the board works by keyboard alone", async ({ page, email }) => {
  await open(page, email, "checkout");
  await page.keyboard.press("/");
  await expect(page.getByRole("searchbox", { name: words.find })).toBeFocused();
  // "For you", the AI, Reconcile and "Write report" stand between them.
  for (let presses = 0; presses < 5; presses += 1) {
    // oxlint-disable-next-line no-await-in-loop -- keys are pressed one after another
    await page.keyboard.press("Tab");
  }
  await expect(canvas(page)).toBeFocused();
  // It starts at the first card.
  await expect(current(page)).toHaveCount(1);
  const first = await current(page).getAttribute("id");
  await expect(canvas(page)).toHaveAttribute("aria-activedescendant", first);

  await page.keyboard.press("ArrowRight");
  await expect(current(page)).not.toHaveAttribute("id", first);
  await page.keyboard.press("ArrowLeft");
  await expect(current(page)).toHaveAttribute("id", first);

  for (let presses = 0; presses < 5; presses += 1) {
    // oxlint-disable-next-line no-await-in-loop -- keys are pressed one after another
    await page.keyboard.press("+");
  }
  expect(await zoomNow(page)).toBeGreaterThan(0.9);
  for (const key of ["PageDown", "ArrowDown", "ArrowRight", "PageDown", "PageUp"]) {
    // oxlint-disable-next-line no-await-in-loop -- keys are pressed one after another
    await page.keyboard.press(key);
    // oxlint-disable-next-line no-await-in-loop -- keys are pressed one after another
    await expect(current(page)).toBeInViewport({ ratio: 0.99 });
  }
  await page.keyboard.press("0");
  await expect(cards(page)).toHaveCount(63);

  await page.keyboard.press("?");
  const list = page.getByRole("dialog", { name: words.keysList.title });
  await expect(list).toBeVisible();
  await expectAccessible(page);
  await page.keyboard.press("Escape");
  await expect(list).toBeHidden();
  await expect(canvas(page)).toBeFocused();
});

test("searching fades the other cards, and Enter goes to the first match", async ({
  page,
  email,
}) => {
  await open(page, email, "checkout");
  const search = page.getByRole("searchbox", { name: words.find });
  await search.fill("orders.customer_id");
  await expect(cards(page)).toHaveCount(63);
  await expect.poll(() => faded(page).count()).toBeGreaterThan(50);
  await search.press("Enter");
  await expect(canvas(page)).toBeFocused();
  await expect(current(page)).toContainText("Missing index on orders.customer_id");
  await expect(current(page)).toBeInViewport({ ratio: 0.99 });

  await search.press("Escape");
  await expect(faded(page)).toHaveCount(0);
});

test("a run and what waits for me fade the rest, and stay after a reload", async ({
  page,
  email,
}) => {
  await open(page, email, "checkout");
  await button(page, "Peak").click();
  await expect(page).toHaveURL(/[?&]run=\d/u);
  await expect.poll(() => faded(page).count()).toBeGreaterThan(20);
  await expect(cards(page)).toHaveCount(63);
  await button(page, words.allRuns).click();
  await expect(faded(page)).toHaveCount(0);

  await page.getByRole("button", { name: words.forYou.replace("{count}", "10") }).click();
  await expect(faded(page)).toHaveCount(53);
  await page.reload();
  await expect(faded(page)).toHaveCount(53);
});

test("a click far out goes to the card, and dragging moves the board", async ({ page, email }) => {
  await open(page, email, "checkout");
  await cards(page).filter({ hasText: "Connection pool exhausted" }).click();
  await expect(current(page)).toContainText("Connection pool exhausted");
  // As close as leaves room for the cards that it is tied to.
  await expect(page.locator('.board[data-level="near"]')).toBeVisible();
  await page.waitForTimeout(600);
  const zoom = await zoomNow(page);
  expect(zoom).toBeGreaterThan(0.62);
  expect(zoom).toBeLessThanOrEqual(0.88);
  await expect(cards(page).filter({ hasText: "Missing index on orders" })).toBeInViewport({
    ratio: 1,
  });

  const before = await current(page).boundingBox();
  // Above the card: on it, the card would move and not the board.
  await page.mouse.move(before.x + 40, before.y - 15);
  await page.mouse.down();
  await page.mouse.move(before.x + 140, before.y + 35, { steps: 5 });
  await page.mouse.up();
  await expect
    .poll(async () => Math.round((await current(page).boundingBox()).x - before.x))
    .toBe(100);
});

test("far out, every card takes its own clicks", async ({ page, email }) => {
  await open(page, email, "incidents");
  const wrong = await cards(page).evaluateAll((all) =>
    all
      .filter((card) => {
        const { x, y, width, height } = card.getBoundingClientRect();
        return !card.contains(document.elementFromPoint(x + width / 2, y + height / 2));
      })
      .map((card) => card.ariaLabel),
  );
  expect(wrong).toEqual([]);
});

/** How far the frame on the map is from what the screen really shows. */
const frameIsOff = (page) =>
  page.locator(".board").evaluate((board) => {
    const { a, e } = new DOMMatrix(
      getComputedStyle(board.querySelector(".react-flow__viewport")).transform,
    );
    const frame = document.querySelector("svg rect.stroke-ink");
    const x = Math.abs(Number(frame.getAttribute("x")) + e / a);
    return Math.max(x, Math.abs(Number(frame.getAttribute("width")) - board.clientWidth / a));
  });

test("the map follows a single step of the wheel, and a new window size", async ({
  page,
  email,
}) => {
  await open(page, email, "checkout");
  await zoomTo(page, 0.8);
  await page.waitForTimeout(250);
  await page.mouse.wheel(30, 0);
  await expect.poll(() => frameIsOff(page)).toBeLessThan(1);
  await page.setViewportSize({ width: 1000, height: 700 });
  await expect.poll(() => frameIsOff(page)).toBeLessThan(1);

  // Shown whole, it stays whole.
  await page.keyboard.press("0");
  await page.setViewportSize({ width: 1300, height: 800 });
  await expect(page.getByRole("list", { name: words.legend })).toBeVisible();
  const last = page.locator(".problem").last();
  await expect(last).toBeInViewport({ ratio: 0.99 });
});

test("Esc leaves the search, and the next one starts empty", async ({ page, email }) => {
  await open(page, email, "checkout");
  const search = page.getByRole("searchbox", { name: words.find });
  await page.keyboard.press("/");
  await page.keyboard.type("index");
  await page.keyboard.press("Enter");
  await page.keyboard.press("/");
  await page.keyboard.type("pool");
  await expect(search).toHaveValue("pool");
  await page.keyboard.press("Escape");
  await expect(search).toHaveValue("");
  await expect(canvas(page)).toBeFocused();
});

test("after a click on the tools, the arrow keys move on the board", async ({ page, email }) => {
  await open(page, email, "checkout");
  await button(page, words.zoomIn).click();
  await page.keyboard.press("ArrowDown");
  await expect(current(page)).toHaveCount(1);
});

test("with more than seven runs there is a list, which shows the one in the address", async ({
  page,
  email,
}) => {
  await logIn(page, email);
  await page.goto("/demo/incidents?run=7");
  const runs = page.getByRole("combobox", { name: words.runs });
  await expect(runs).not.toHaveText(words.allRuns);
  await runs.click();
  await page.getByRole("option", { name: words.allRuns }).click();
  await expect(page).toHaveURL(/incidents$/);
});

test("a board that can't load can be tried again", async ({ page, email }) => {
  await logIn(page, email);
  await page.route("**/api/sessions", (route) => route.abort());
  await page.goto("/demo/checkout");
  await expect(heading(page, words.broken)).toBeVisible({ timeout: 20_000 });
  await expectAccessible(page);
  await page.unroute("**/api/sessions");
  await button(page, text.loading.retry).click();
  await expect(cards(page)).toHaveCount(63);
});
