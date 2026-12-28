// oxlint-disable no-await-in-loop -- one page after the other
/* What each theme changes. Every other test runs in Casebook. */
import { readFileSync } from "node:fs";
import path from "node:path";

import {
  button,
  choose as chooseFiles,
  expect,
  expectAccessible,
  heading,
  logIn,
  logInToSessions,
  openRun,
  test,
  text,
} from "./fixtures.mjs";

const words = text.theme;

test.use({ viewport: { width: 1440, height: 900 }, contextOptions: { reducedMotion: "reduce" } });

/** The browser remembers the last one, and the server says which one it is after the login. */
const remember = (page, theme) =>
  page.addInitScript((value) => {
    localStorage.setItem("redthread.theme", value);
  }, theme);
const theme = (page) => page.locator("html").getAttribute("data-theme");
const pick = (page, name) =>
  page.getByRole("group", { name: words.title }).getByRole("button", { name, exact: true });

/** Picks it, and waits until the server has it. */
async function choose(page, name) {
  const saved = page.waitForResponse("**/api/me/theme");
  await pick(page, words.names[name]).click();
  expect(await theme(page)).toBe(name);
  expect((await saved).status()).toBe(204);
}

test("a picked theme shows at once, and in another browser after the login", async ({
  page,
  browser,
  baseURL,
  address,
  email,
}) => {
  await logInToSessions(page, email);
  await expect(pick(page, words.names.casebook)).toHaveAttribute("aria-pressed", "true");
  await choose(page, "clean");
  await expect(pick(page, words.names.clean)).toHaveAttribute("aria-pressed", "true");

  const elsewhere = await browser.newContext({
    baseURL,
    extraHTTPHeaders: { "X-Forwarded-For": address },
  });
  const other = await elsewhere.newPage();
  await other.goto("/login");
  expect(await theme(other)).toBe("casebook");
  await logIn(other, email);
  await expect(other.locator("html")).toHaveAttribute("data-theme", "clean");
  await elsewhere.close();
});

test("a theme that can't be saved is taken back", async ({ page, email }) => {
  await logInToSessions(page, email);
  await page.route("**/api/me/theme", (route) => route.abort());
  await pick(page, words.names.clean).click();
  await expect(page.getByRole("alert")).toHaveText(text.errors.unreachable);
  expect(await theme(page)).toBe("casebook");
});

test("the loading screen has the theme already", async ({ page, email }) => {
  await logInToSessions(page, email);
  await choose(page, "clean");
  const { promise: wait, resolve: release } = Promise.withResolvers();
  await page.route("**/assets/main-*.js", async (route) => {
    await wait;
    await route.continue();
  });
  await page.reload({ waitUntil: "commit" });
  await expect(page.getByRole("status")).toHaveText(text.loading.app);
  expect(await theme(page)).toBe("clean");
  release();
  await expect(heading(page, text.sessions.title)).toBeVisible();
});

test("the board has no decoration in Clean", async ({ page, email }) => {
  await logInToSessions(page, email);
  await choose(page, "clean");
  await page.goto("/demo/checkout");
  await page.locator(".react-flow .card").filter({ hasText: "Connection pool exhausted" }).click();
  await expect(page.locator(".board")).toHaveAttribute("data-level", "near");
  await expect(page.locator(".board")).toHaveCSS("background-image", "none");
  await expect(page.locator(".board canvas")).toHaveCount(0);
  await expect(page.locator(".wires-over .thread").first()).toBeAttached();
  await expect(page.locator(".wires-over .pin")).toHaveCount(0);
  await expect(page.locator(".card-seal").first()).toBeHidden();
  // From one edge to the other in one curve, without hanging.
  const curves = await page
    .locator(".wires-over .thread")
    .evaluateAll((threads) => threads.map((thread) => thread.getAttribute("d")));
  for (const curve of curves) expect(curve).toMatch(/^M[\d. -]+C[\d. -]+$/u);
  await expectAccessible(page, [], ".side-panel");
});

test("nothing is hard to read in Clean", async ({ page, email }) => {
  await logInToSessions(page, email);
  await choose(page, "clean");
  await expectAccessible(page);
  await remember(page, "clean");
  await page.goto(process.env.E2E_GALLERY_URL);
  await expect(heading(page, "Components")).toBeVisible();
  expect(await theme(page)).toBe("clean");
  await expectAccessible(page);
});

const card = (page, name) => page.locator(".react-flow .card").filter({ hasText: name }).first();
const TYPEFACES = /AbrilFatface|OldStandard|SpecialElite|LaBelleAurore/u;

const given = (name) => ({
  name,
  mimeType: "text/plain",
  buffer: readFileSync(path.join(process.env.E2E_SCENARIOS, "login-cascade", name)),
});

/** What stands outside its own card, or over what follows it. */
const runsOut = (page) =>
  page.locator(".react-flow .card").evaluateAll((cards) =>
    cards.flatMap((one) => {
      const paper = one.getBoundingClientRect();
      return [
        ...one.querySelectorAll(
          ".card-top, .card-value, .card-title, .card-short-title, .card-body, .card-foot",
        ),
      ]
        .filter((part) => part.checkVisibility({ visibilityProperty: true }))
        .filter((part) => {
          const { top, right, bottom, left } = part.getBoundingClientRect();
          return (
            top < paper.top - 1 ||
            right > paper.right + 1 ||
            bottom > paper.bottom + 1 ||
            left < paper.left - 1
          );
        })
        .map((part) => `${part.className}: ${part.textContent}`);
    }),
  );

test("nothing is hard to read on Detective's pages", async ({ page, email }) => {
  test.slow();
  await remember(page, "detective");
  await page.goto("/login");
  await expect(heading(page, text.login.title)).toBeVisible();
  expect(await theme(page)).toBe("detective");
  await expectAccessible(page);

  const run = await openRun(page, email);
  const saved = await page.request.put("/api/me/theme", {
    data: { theme: "detective" },
    headers: { Origin: new URL(page.url()).origin },
  });
  expect(saved.status()).toBe(204);
  await page.reload();
  await expect(page.locator("html")).toHaveAttribute("data-theme", "detective");
  await chooseFiles(page, given("results.jtl"), given("script.jmx"));
  await expect(page.getByRole("region", { name: text.results.numbers })).toBeVisible({
    timeout: 60_000,
  });
  await expectAccessible(page);

  const [project] = await (await page.request.get("/api/projects")).json();
  const [campaign] = await (await page.request.get(`/api/projects/${project.id}/campaigns`)).json();
  for (const [where, title] of [
    [`/runs/${run}/script`, text.parsed.title],
    ["/projects", text.projects.title],
    [`/projects/${project.id}`, "Webshop"],
    [`/campaigns/${campaign.id}`, "Checkout Q3"],
    ["/sessions", text.sessions.title],
    ["/about", text.about.title],
  ]) {
    await page.goto(where);
    await expect(heading(page, title)).toBeVisible();
    await expect(page.getByRole("status").filter({ visible: true })).toHaveCount(0);
    expect(await theme(page)).toBe("detective");
    await expectAccessible(page);
  }
  await page.goto("/demo/checkout/report");
  await page.getByRole("button", { name: text.report.empty.write }).click();
  await expect(page.getByRole("article")).toBeVisible();
  await expectAccessible(page);
});

test("nothing is hard to read in Detective's components", async ({ page }) => {
  await remember(page, "detective");
  await page.goto(process.env.E2E_GALLERY_URL);
  await expect(heading(page, "Components")).toBeVisible();
  expect(await theme(page)).toBe("detective");
  await expectAccessible(page);
});

test("Casebook doesn't load Detective's typefaces", async ({ page, email }) => {
  const loaded = [];
  page.on("request", (request) => {
    if (TYPEFACES.test(request.url())) loaded.push(request.url());
  });
  await logInToSessions(page, email);
  await page.goto("/demo/checkout");
  await expect(card(page, "Connection pool exhausted")).toBeVisible();
  expect(loaded).toEqual([]);
  await page.goto("/sessions");
  await choose(page, "detective");
  await expect.poll(() => loaded.length).toBeGreaterThan(0);
});

test("the demo board is in Detective after picking it", async ({ page, email }) => {
  await logInToSessions(page, email);
  await choose(page, "detective");
  await page.goto("/demo/checkout");
  await card(page, "Garbage collection pauses").click();
  await expect(page.locator(".board")).toHaveAttribute("data-level", "near");
  expect(await theme(page)).toBe("detective");
  const ruledOut = card(page, "Garbage collection pauses");
  await expect(ruledOut.locator(".card-stamp")).toBeVisible();
  await expect(ruledOut.locator(".card-title")).toHaveCSS("text-decoration-line", "none");
  await expect(page.locator(".wires-over .pin").first()).toBeAttached();
  await expectAccessible(page);
});

test("forty incidents can be read in Detective, near and far", async ({ page, email }) => {
  await logInToSessions(page, email);
  await choose(page, "detective");
  await page.goto("/demo/incidents");
  const board = page.locator(".board");
  await expect(board).toHaveAttribute("data-level", "far");
  await expectAccessible(page);
  await page.locator(".react-flow .card").first().click();
  await page.keyboard.press("Escape");
  await expect(board).toHaveAttribute("data-level", "near");
  await expectAccessible(page);
  // As many cards as fit on a very large screen.
  await page.setViewportSize({ width: 4000, height: 3000 });
  await expect.poll(() => page.locator(".react-flow .card").count()).toBeGreaterThan(20);
  expect(await runsOut(page)).toEqual([]);
  await button(page, text.board.zoomOut).click();
  await button(page, text.board.zoomOut).click();
  await expect(board).toHaveAttribute("data-level", "mid");
  expect(await runsOut(page)).toEqual([]);
});
