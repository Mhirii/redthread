/* What each theme changes. Every other test runs in Casebook. */
import {
  expect,
  expectAccessible,
  heading,
  logIn,
  logInToSessions,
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
