/* What only the binary with the built front end in it can show. */
import {
  button,
  expect,
  expectAccessible,
  heading,
  logIn,
  password,
  submitLogin,
  test,
  text,
} from "./fixtures.mjs";

/** The script the page loads first. */
const entryScript = (html) => /<script[^>]* src="(\/assets\/[^"]+\.js)"/.exec(html)[1];

test("the binary serves the built files compressed and cacheable", async ({ request }) => {
  const page = await request.get("/some/page", { headers: { "Accept-Encoding": "br" } });
  expect(page.headers()).toMatchObject({ "content-encoding": "br", "cache-control": "no-store" });

  const script = entryScript(await page.text());
  const assets = await Promise.all(
    ["br", "gzip"].map((encoding) =>
      request.get(script, { headers: { "Accept-Encoding": encoding } }),
    ),
  );
  expect(assets.map((asset) => asset.headers()["content-encoding"])).toEqual(["br", "gzip"]);
  for (const asset of assets) {
    expect(asset.status()).toBe(200);
    expect(asset.headers()).toMatchObject({
      "cache-control": "public, max-age=31536000, immutable",
      vary: "Accept-Encoding",
    });
  }
  expect((await request.get("/assets/gone.js")).status()).toBe(404);
});

const elsewhere = "http://elsewhere.test";

/** Serves the login page with an inline script and one from another site put into it. */
async function injectScripts(page, { keepPolicy }) {
  await page.route(`${elsewhere}/**`, (route) =>
    route.fulfill({ contentType: "text/javascript", body: "window.otherRan = true;" }),
  );
  await page.route("**/login", async (route) => {
    const response = await route.fetch();
    const headers = response.headers();
    // The body below is no longer what these describe.
    delete headers["content-encoding"];
    delete headers["content-length"];
    if (!keepPolicy) delete headers["content-security-policy"];
    const injected = `<script>window.inlineRan = true</script><script src="${elsewhere}/x.js"></script>`;
    const body = (await response.text()).replace("</head>", `${injected}</head>`);
    await route.fulfill({ status: response.status(), headers, body });
  });
  await page.goto("/login");
  await expect(heading(page, text.login.title)).toBeVisible();
  return page.evaluate(() => [window.inlineRan === true, window.otherRan === true]);
}

test("injected scripts don't run", async ({ page, violations }) => {
  expect(await injectScripts(page, { keepPolicy: true })).toEqual([false, false]);
  await expect.poll(() => violations.length).toBe(2);
  // These two were the point. The fixture fails on any other.
  violations.length = 0;
});

// Without this, the test above could pass because the scripts never had a chance.
test("the injected scripts do run without the policy", async ({ page }) => {
  expect(await injectScripts(page, { keepPolicy: false })).toEqual([true, true]);
});

test("a missing chunk reloads the page once", async ({ page, email }) => {
  let loads = 0;
  page.on("request", (request) => {
    if (request.resourceType() === "document") loads += 1;
  });
  // As after an update, when an old page asks for a file the new version doesn't have.
  await page.route("**/assets/projects.index-*.js", (route) => route.fulfill({ status: 404 }));
  await page.goto("/login");

  await submitLogin(page, email, password);

  // The words also show for a moment just before the reload.
  await expect.poll(() => loads).toBe(2);
  await expect(page.getByRole("alert")).toHaveText(text.broken.what);
  await expect(heading(page, text.broken.title)).toBeFocused();
  expect(loads).toBe(2);
  await expect(page.getByRole("link", { name: text.bar.you, exact: true })).toBeHidden();
  await expectAccessible(page);

  await page.unroute("**/assets/projects.index-*.js");
  await button(page, text.loading.retry).click();
  await expect(heading(page, text.projects.title)).toBeVisible();
});

test("a page that doesn't exist says so", async ({ page }) => {
  await page.goto("/nowhere");
  await expect(heading(page, text.notFound.title)).toBeVisible();
  await expectAccessible(page);
});

test("the typefaces arrive, and only the ones in use", async ({ page, email }) => {
  const typefaces = new Set();
  page.on("response", (response) => {
    const { pathname } = new URL(response.url());
    if (!pathname.endsWith(".woff2")) return;
    expect(response.headers()["content-type"]).toBe("font/woff2");
    typefaces.add(/([A-Za-z]+-\d+)-[^/]*$/.exec(pathname)[1]);
  });
  await logIn(page, email);
  await page.evaluate(() => document.fonts.ready);
  expect(typefaces).toEqual(new Set(["BodoniModa-500", "Geist-400", "Geist-500", "Geist-600"]));
});

const held = (page, files) => {
  let release;
  const wait = new Promise((resolve) => {
    release = resolve;
  });
  return page
    .route(files, async (route) => {
      await wait;
      await route.continue();
    })
    .then(() => release);
};

test("while the app loads, a screen says so, and then admits that it is slow", async ({ page }) => {
  const release = await held(page, "**/assets/main-*.js");
  await page.goto("/login", { waitUntil: "commit" });

  const status = page.getByRole("status");
  await expect(status).toHaveText(text.loading.app);
  // It says so after 5 seconds, which is also how long a check waits by default.
  await expect(status).toContainText(text.loading.slow, { timeout: 15_000 });
  await expectAccessible(page);

  release();
  await expect(heading(page, text.login.title)).toBeFocused();
  await expect(page.getByText(text.loading.app)).toHaveCount(0);
});

test("the loading screen waits a moment before it shows", async ({ page }) => {
  await page.clock.install({ time: 0 });
  await page.clock.pauseAt(1000);
  const release = await held(page, "**/assets/main-*.js");
  await page.goto("/login", { waitUntil: "commit" });
  const status = page.getByRole("status");
  await expect(status).toBeAttached();

  await page.clock.runFor(299);
  await expect(status).toHaveText("");
  await page.clock.runFor(1);
  await expect(status).toHaveText(text.loading.app);

  // It goes at once, with the clock still standing.
  release();
  await expect(heading(page, text.login.title)).toBeVisible();
  await expect(page.getByText(text.loading.app)).toHaveCount(0);
});

test("the loading screen stands still with reduced motion", async ({ page }) => {
  await page.emulateMedia({ reducedMotion: "reduce" });
  const release = await held(page, "**/assets/main-*.js");
  await page.goto("/login", { waitUntil: "commit" });
  await expect(page.getByRole("status")).toHaveText(text.loading.app);
  expect(await page.evaluate(() => document.getAnimations().length)).toBe(0);
  release();
  await expect(heading(page, text.login.title)).toBeVisible();
});

test("the next page's loading screen gives way to it", async ({ page, email }) => {
  const release = await held(page, "**/assets/projects.index-*.js");
  await page.goto("/login");
  await submitLogin(page, email, password);
  await expect(page.getByRole("status").filter({ hasText: text.loading.page })).toBeVisible();
  release();
  await expect(heading(page, text.projects.title)).toBeFocused();
  await expect(page.getByText(text.loading.page)).toHaveCount(0);
});

test("an app that can't load says so, and loads on a second try", async ({ page }) => {
  await page.route("**/assets/main-*.js", (route) => route.abort());
  await page.goto("/login");
  await expect(page.getByRole("alert")).toContainText(text.loading.failed);
  await expectAccessible(page);

  await page.unroute("**/assets/main-*.js");
  await page.keyboard.press("Tab");
  await expect(button(page, text.loading.retry)).toBeFocused();
  await page.keyboard.press("Enter");
  await expect(heading(page, text.login.title)).toBeVisible();
});
