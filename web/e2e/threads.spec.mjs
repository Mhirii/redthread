/* Red threads and links, on the demo boards and on the page of components. */
import { button, expect, expectAccessible, logIn, test, text } from "./fixtures.mjs";

const words = text.board;
const effects = words.keysList.effects;
const canvas = (page) => page.locator(".board canvas");
const over = (page) => page.locator(".wires-over .thread");
const links = (page) => page.locator(".wires-under > *");
const card = (page, name) => page.locator(".react-flow .card").filter({ hasText: name });
const faded = (page) => page.locator(".react-flow .card[data-faded]");

test.use({
  viewport: { width: 1440, height: 900 },
  contextOptions: { reducedMotion: "no-preference" },
});

/** What the person switched low effects to. The browsers here have no graphics card, so left alone
 *  the board may find them slow. */
const choose = (page, low) =>
  page.addInitScript((value) => {
    localStorage.setItem("redthread.low-effects", value);
  }, low);

/** Counts every frame that the page asks for. */
const countFrames = (page) =>
  page.addInitScript(() => {
    const ask = globalThis.requestAnimationFrame.bind(globalThis);
    globalThis.framesAsked = 0;
    globalThis.requestAnimationFrame = (draw) => {
      globalThis.framesAsked += 1;
      return ask(draw);
    };
  });
const frames = (page) => page.evaluate(() => globalThis.framesAsked);

/** Until it asks for none in half a second. */
async function untilIdle(page) {
  await expect(async () => {
    const before = await frames(page);
    await page.waitForTimeout(500);
    expect(await frames(page)).toBe(before);
  }).toPass({ timeout: 20_000 });
}

async function open(page, email, demo = "checkout") {
  await logIn(page, email);
  await page.goto(`/demo/${demo}`);
  await expect(page.locator(".react-flow .card").first()).toBeVisible();
}

const goTo = async (page, name) => {
  await card(page, name).click();
  await expect(page.locator(".board")).toHaveAttribute("data-level", "near");
};

test("PixiJS and WASM come after the cards, and draw the threads up close", async ({
  page,
  email,
}) => {
  await choose(page, "off");
  const cardsThen = [];
  page.on("request", (request) => {
    if (!request.url().endsWith(".wasm")) return;
    cardsThen.push(page.locator(".react-flow .card").count());
  });
  await open(page, email);
  await expect(canvas(page)).toHaveCount(1);
  expect(await Promise.all(cardsThen)).toEqual([63]);

  // Far out they are plain curves.
  await expect(canvas(page)).toBeHidden();
  const { length } = await over(page).all();
  expect(length).toBeGreaterThan(8);
  await goTo(page, "Connection pool exhausted");
  await expect(canvas(page)).toBeVisible();
  await expect(over(page)).toHaveCount(0);
});

for (const low of ["off", "on"]) {
  test(`an idle board asks for no frames, with low effects ${low}`, async ({ page, email }) => {
    test.slow();
    await choose(page, low);
    await countFrames(page);
    await open(page, email, "incidents");
    if (low === "off") await expect(canvas(page)).toHaveCount(1);
    for (const presses of [0, 9]) {
      for (let press = 0; press < presses; press += 1) {
        // oxlint-disable-next-line no-await-in-loop -- keys are pressed one after another
        await page.keyboard.press("+");
      }
      // oxlint-disable-next-line no-await-in-loop -- first far out, then up close
      await untilIdle(page);
      // oxlint-disable-next-line no-await-in-loop -- first far out, then up close
      const before = await frames(page);
      // oxlint-disable-next-line no-await-in-loop -- first far out, then up close
      await page.waitForTimeout(5_000);
      // oxlint-disable-next-line no-await-in-loop -- first far out, then up close
      expect(await frames(page)).toBe(before);
    }
  });
}

test("low effects loads neither PixiJS nor WASM, and is remembered", async ({ page, email }) => {
  const loaded = [];
  page.on("request", (request) => loaded.push(request.url()));
  const heavy = () => loaded.filter((url) => /hanging|physics/u.test(url));
  await choose(page, "on");
  await open(page, email);
  await goTo(page, "Connection pool exhausted");
  await expect(over(page).first()).toBeVisible();
  await expect(page.locator(".pin").first()).toBeVisible();
  expect(heavy()).toEqual([]);

  await button(page, words.keysList.open).click();
  const low = page.getByRole("switch", { name: effects.name, exact: true });
  await expect(low).toBeChecked();
  await expectAccessible(page);
  await low.focus();
  await page.keyboard.press("Space");
  await expect(low).not.toBeChecked();
  await expect(canvas(page)).toHaveCount(1);
  expect(heavy().length).toBeGreaterThan(1);
  await page.keyboard.press("Space");
  await expect(canvas(page)).toHaveCount(0);
  expect(await page.evaluate(() => localStorage.getItem("redthread.low-effects"))).toBe("on");
});

test("with reduced motion, low effects is on by itself", async ({ page, email }) => {
  await page.emulateMedia({ reducedMotion: "reduce" });
  await open(page, email);
  await expect(page.locator(".board")).toHaveAttribute("data-low", "true");
  await expect(canvas(page)).toHaveCount(0);
  await button(page, words.keysList.open).click();
  await expect(page.getByText(effects.calm)).toBeVisible();
});

test("without WebGL the threads are plain curves", async ({ page, email }) => {
  await choose(page, "off");
  await page.addInitScript(() => {
    // oxlint-disable-next-line typescript/unbound-method -- called on its canvas below
    const real = HTMLCanvasElement.prototype.getContext;
    HTMLCanvasElement.prototype.getContext = function getContext(kind, ...rest) {
      return kind.startsWith("webgl") ? null : real.call(this, kind, ...rest);
    };
    delete globalThis.OffscreenCanvas;
  });
  await open(page, email);
  await expect(page.locator(".board")).toHaveAttribute("data-low", "true");
  await goTo(page, "Connection pool exhausted");
  await expect(over(page).first()).toBeVisible();
  await button(page, words.keysList.open).click();
  await expect(page.getByRole("switch", { name: effects.name, exact: true })).toBeDisabled();
  await expect(page.getByText(effects.unable)).toBeVisible();
});

/** One that nothing covers. The opened card takes part of the board. */
async function clickFreeProblem(page) {
  await page.waitForTimeout(600);
  const free = await page.locator(".problem").evaluateAll((problems) => {
    const spots = problems.flatMap((problem) => {
      const { left, right, top, bottom } = problem.getBoundingClientRect();
      // Any of these may be out of sight.
      return [top + 8, (top + bottom) / 2, bottom - 8]
        .flatMap((y) => [left + 8, (left + right) / 2, right - 8].map((x) => ({ x, y })))
        .filter(({ x, y }) => document.elementFromPoint(x, y)?.closest(".problem") === problem);
    });
    return spots.at(-1);
  });
  await page.mouse.click(free.x, free.y);
}

test("a picked card shows its links and fades what isn't connected", async ({ page, email }) => {
  await choose(page, "on");
  await open(page, email);
  await expect(links(page)).toHaveCount(0);
  await goTo(page, "Missing index on orders.customer_id");
  await expect(links(page)).not.toHaveCount(0);
  await expect(card(page, "Garbage collection pauses")).toHaveAttribute("data-faded", "true");
  await expect(card(page, "Connection pool exhausted")).not.toHaveAttribute("data-faded");

  // Esc lets go of it and stays there.
  await page.keyboard.press("Escape");
  await expect(faded(page)).toHaveCount(0);
  await expect(page.locator(".card[data-current]")).toHaveCount(1);

  // By keyboard: moving shows the links, and Enter fades the rest.
  await page.keyboard.press("ArrowRight");
  await expect(links(page)).not.toHaveCount(0);
  await expect(faded(page)).toHaveCount(0);
  await page.keyboard.press("Enter");
  await expect(faded(page)).not.toHaveCount(0);

  // So does a click on the empty board.
  await clickFreeProblem(page);
  await expect(faded(page)).toHaveCount(0);
  await expect(links(page)).toHaveCount(0);
});

test("asking for something else lets go of the picked card", async ({ page, email }) => {
  await choose(page, "on");
  await open(page, email);
  const forYou = page.getByRole("button", { name: words.forYou.replace("{count}", "10") });
  const others = [
    () => forYou.click(),
    () => page.getByRole("searchbox", { name: words.find }).fill("memory"),
  ];
  for (const ask of others) {
    // oxlint-disable-next-line no-await-in-loop -- one after another
    await page.keyboard.press("0");
    // oxlint-disable-next-line no-await-in-loop -- one after another
    await goTo(page, "Connection pool exhausted");
    // oxlint-disable-next-line no-await-in-loop -- one after another
    await ask();
    // oxlint-disable-next-line no-await-in-loop -- one after another
    await page.locator("[role=application]").press("0");
    // oxlint-disable-next-line no-await-in-loop -- one after another
    await expect(page.locator(".react-flow .card")).toHaveCount(63);
    // oxlint-disable-next-line no-await-in-loop -- one after another
    await expect.poll(() => faded(page).count()).toBeLessThan(63);
    // oxlint-disable-next-line no-await-in-loop -- one after another
    await expect(faded(page)).not.toHaveCount(0);
    // oxlint-disable-next-line no-await-in-loop -- one after another
    if (ask === others[0]) await forYou.click();
  }

  // A problem that is clicked from far away isn't faded when the board gets there.
  await page.getByRole("searchbox", { name: words.find }).fill("");
  await card(page, "Missing index on orders.customer_id").click();
  await page.keyboard.press("-");
  await page.keyboard.press("-");
  await expect(page.locator(".board")).toHaveAttribute("data-level", "mid");
  await clickFreeProblem(page);
  await expect(faded(page)).toHaveCount(0);
});

test("far out, threads end at the edges of their cards at every zoom", async ({ page, email }) => {
  await choose(page, "on");
  await open(page, email, "incidents");
  for (let step = 0; step < 4; step += 1) {
    // oxlint-disable-next-line no-await-in-loop -- one zoom after another
    const off = await page.locator(".board").evaluate((board) => {
      const boxes = [...board.querySelectorAll(".card")].map((one) => one.getBoundingClientRect());
      const isAtEdge = ({ x, y }) =>
        boxes.some(
          (box) =>
            Math.min(Math.abs(box.left - x), Math.abs(box.right - x)) < 1 &&
            Math.abs((box.top + box.bottom) / 2 - y) < 1,
        );
      const threads = [...board.querySelectorAll(".wires-over .thread")];
      const ends = threads.flatMap((thread) =>
        [0, thread.getTotalLength()].map((at) =>
          thread.getPointAtLength(at).matrixTransform(thread.getScreenCTM()),
        ),
      );
      return { threads: threads.length, off: ends.filter((end) => !isAtEdge(end)).length };
    });
    expect(off.off).toBe(0);
    expect(off.threads).toBeGreaterThan(40);
    // oxlint-disable-next-line no-await-in-loop -- one zoom after another
    await page.mouse.move(700, 400);
    // oxlint-disable-next-line no-await-in-loop -- one zoom after another
    await page.mouse.wheel(0, -120);
    // oxlint-disable-next-line no-await-in-loop -- one zoom after another
    await page.waitForTimeout(300);
  }
});

test("a confirmed chain draws itself, any key skips that, and a moved card sways", async ({
  page,
}) => {
  await choose(page, "off");
  await countFrames(page);
  await page.goto(process.env.E2E_GALLERY_URL);
  const part = page.getByRole("region", { name: "Thread", exact: true });
  await expect(part.locator("canvas")).toHaveCount(1);
  await untilIdle(page);

  const moves = async () => {
    const before = await frames(page);
    await page.waitForTimeout(300);
    return (await frames(page)) - before;
  };
  await button(part, "Take back").click();
  await untilIdle(page);
  await button(part, "Confirm").click();
  expect(await moves()).toBeGreaterThan(3);
  await page.keyboard.press("Shift");
  await page.waitForTimeout(200);
  expect(await moves()).toBe(0);

  await button(part, "Move the idea").click();
  expect(await moves()).toBeGreaterThan(3);
  await untilIdle(page);
});
