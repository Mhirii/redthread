/* Whether things move: what the computer asks for, and what the person chose. And what a card and a
   stack show. */
import { randomUUID } from "node:crypto";

import {
  button,
  expect,
  expectAccessible,
  logIn,
  openRun,
  openSessions,
  test,
  text,
} from "./fixtures.mjs";

const words = text.board;
const { names, still, title, turnOn, leave } = text.motion;
const canvas = (page) => page.getByRole("application", { name: words.keys });
const card = (page, name) => page.locator(".react-flow .card").filter({ hasText: name });
const moves = (page) => page.locator("html").getAttribute("data-motion");
const fanCards = (page) => page.locator(".fan-card");

test.use({ viewport: { width: 1440, height: 900 }, contextOptions: { reducedMotion: "reduce" } });

async function openDemo(page) {
  await page.goto("/demo/checkout");
  await expect(page.locator(".react-flow .card").first()).toBeVisible();
}

async function goTo(page, name) {
  const search = page.getByRole("searchbox", { name: words.find });
  await search.fill(name);
  await search.press("Enter");
  await expect(card(page, name)).toHaveAttribute("data-current", "true");
  await canvas(page).press("Escape");
}

/** How long the fan takes to open, in seconds. */
async function fanTime(page) {
  await goTo(page, "Connection pool exhausted");
  await canvas(page).press("f");
  const time = await fanCards(page)
    .first()
    .evaluate((element) => Number.parseFloat(getComputedStyle(element).animationDuration));
  await page.keyboard.press("Escape");
  await expect(page.locator(".fan")).toHaveCount(0);
  return time;
}

async function choose(page, name) {
  await button(page, words.keysList.open).click();
  const choice = page.getByRole("group", { name: title });
  await choice.getByRole("button", { name, exact: true }).click();
  await page.keyboard.press("Escape");
  await expect(choice).toHaveCount(0);
}

test("the board says once why nothing moves, and turns it on", async ({ page, email }) => {
  await logIn(page, email);
  await openDemo(page);
  expect(await moves(page)).toBe("none");
  await expect(page.getByText(still)).toBeVisible();
  await expectAccessible(page);
  expect(await fanTime(page)).toBeLessThan(0.001);

  await button(page, turnOn).click();
  await expect(page.getByText(still)).toHaveCount(0);
  await expect(canvas(page)).toBeFocused();
  expect(await fanTime(page)).toBeGreaterThan(0.5);

  // It stays so, and a page that opens has it at once.
  await page.reload();
  await expect(page.locator(".react-flow .card").first()).toBeVisible();
  expect(await moves(page)).toBe("full");
  await choose(page, names.system);
  expect(await moves(page)).toBe("none");
  await expect(page.getByText(still)).toHaveCount(0);
});

test("the hint stays away once it is closed", async ({ page, email }) => {
  await logIn(page, email);
  await openDemo(page);
  await button(page, leave).click();
  await expect(page.getByText(still)).toHaveCount(0);
  await openDemo(page);
  await expect(page.getByText(still)).toHaveCount(0);
  expect(await moves(page)).toBe("none");
});

test("Never holds on a computer that allows movement", async ({ page, email }) => {
  await page.emulateMedia({ reducedMotion: "no-preference" });
  await logIn(page, email);
  await openSessions(page);
  expect(await moves(page)).toBe("full");
  await page
    .getByRole("group", { name: title })
    .getByRole("button", { name: names.never, exact: true })
    .click();
  expect(await moves(page)).toBe("none");
  await openDemo(page);
  await expect(page.getByText(still)).toHaveCount(0);
  await expect(page.locator(".board")).toHaveAttribute("data-low", "true");
  expect(await fanTime(page)).toBeLessThan(0.001);
});

test("a stack slides out before it fans out, and a picked file opens at once", async ({
  page,
  email,
}) => {
  await logIn(page, email);
  await openDemo(page);
  await button(page, turnOn).click();
  await goTo(page, "Connection pool exhausted");
  const stack = card(page, "Connection pool exhausted").locator(".stack");
  const sheet = () => stack.evaluate((element) => getComputedStyle(element, "::before").transform);
  // The focus of the keyboard slides it out too.
  await canvas(page).blur();
  /** Once it has stopped. */
  let before = "";
  await expect(async () => {
    before = await sheet();
    await page.waitForTimeout(200);
    expect(await sheet()).toBe(before);
  }).toPass();
  await stack.hover();
  await expect.poll(sheet, { intervals: [20] }).not.toBe(before);
  await page.mouse.move(700, 80);
  await page.mouse.move(705, 82);
  await expect(page.locator(".fan")).toHaveCount(0);
  await expect.poll(sheet).toBe(before);

  await stack.hover();
  const second = fanCards(page).nth(1);
  await second.dispatchEvent("click", { detail: 1 });
  // While the others still fold back.
  await expect(page.locator(".side-panel")).toBeVisible({ timeout: 150 });
  await expect(page.locator(".side-panel")).toContainText("orders-svc log");
  await expect(page.locator(".fan")).toHaveCount(0);
});

test("a long text takes two lines on its card, and all of it is in the opened one", async ({
  page,
  email,
}) => {
  const run = await openRun(page, email);
  const found = await (await page.request.get(`/api/runs/${run}`)).json();
  const { campaign } = found.run;
  const long = `${"The pool is full from 14:31 on. ".repeat(19)}This is the end.`;
  const home = { problem: randomUUID(), place: null };
  const idea = (name, body) => ({
    type: "add_node",
    id: randomUUID(),
    home,
    level: "internal",
    content: {
      title: name,
      body,
      by_person: [],
      kind: {
        type: "hypothesis",
        runs: [run],
        status: { type: "open" },
        would_settle: "",
        left_out: null,
      },
    },
  });
  const ops = [
    { type: "add_problem", id: home.problem, name: "Slow", place: null },
    idea("Two lines", "The first of them.\nThe second."),
    idea("Many lines", long),
  ];
  const reply = await page.request.post(`/api/campaigns/${campaign}/board/changes`, {
    data: { batch: randomUUID(), ops },
    headers: { Origin: new URL(page.url()).origin },
  });
  expect(reply.status(), await reply.text()).toBe(200);
  await page.goto(`/campaigns/${campaign}/board`);
  const height = (name) => card(page, name).evaluate((element) => element.offsetHeight);
  await expect(card(page, "Many lines")).toBeVisible();
  expect(await height("Many lines")).toBe(await height("Two lines"));
  await card(page, "Many lines").click();
  await expect(page.locator(".side-panel")).toContainText("This is the end.");
});

test("Enter opens the card and closes a fan that the mouse opened", async ({ page, email }) => {
  await logIn(page, email);
  await openDemo(page);
  await goTo(page, "Connection pool exhausted");
  await card(page, "Connection pool exhausted").locator(".stack").hover();
  await expect(page.locator(".fan")).toBeVisible();
  await canvas(page).press("Enter");
  await expect(page.locator(".side-panel")).toBeVisible();
  await expect(page.locator(".fan")).toHaveCount(0);
});

test("a new card lands, the others glide, and nothing does on a board that opens", async ({
  page,
  email,
}) => {
  await page.emulateMedia({ reducedMotion: "no-preference" });
  /** Every animation of the board, by its name. */
  await page.addInitScript(() => {
    globalThis.animated = [];
    addEventListener("animationstart", (event) => globalThis.animated.push(event.animationName));
    addEventListener("transitionrun", ({ target, propertyName }) => {
      if (target.matches?.(".react-flow__node") && propertyName === "transform") {
        globalThis.animated.push("glide");
      }
    });
  });
  const animated = () => page.evaluate(() => globalThis.animated);
  await logIn(page, email);
  await openDemo(page);
  await page.waitForTimeout(800);
  const opening = await animated();
  for (const name of ["card-lands", "seal-lands", "glide"]) expect(opening).not.toContain(name);

  await goTo(page, "Checkout p90");
  await canvas(page).press("n");
  const form = page.getByRole("dialog").filter({ has: page.locator("form") });
  await form.getByRole("textbox").first().fill("A lock on the orders");
  await form.locator("form").evaluate((element) => element.requestSubmit());
  await expect(card(page, "A lock on the orders")).toBeVisible();
  await expect
    .poll(async () => (await animated()).filter((one) => one === "card-lands"))
    .toHaveLength(1);
  // The others made room for a card that someone moved, and go back when that is undone.
  await canvas(page).press("Alt+ArrowUp");
  await canvas(page).press("Alt+ArrowUp");
  await expect.poll(animated).toContain("glide");

  // A panel that closes slides out, and the board is there at once.
  await canvas(page).press("Enter");
  await expect(page.locator(".side-panel")).toBeVisible();
  await page.keyboard.press("Escape");
  await expect(page.locator(".side-panel")).toHaveCount(0);
  await expect.poll(animated).toContain("panel-out");
  await expect(page.locator(".panel-leaves")).toHaveCount(0);
});
