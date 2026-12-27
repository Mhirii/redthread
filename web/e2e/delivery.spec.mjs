/* What only the binary with the built front end in it can show. */
import { button, expect, heading, password, submitLogin, test, text } from "./fixtures.mjs";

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
  await page.route("**/assets/sessions-*.js", (route) => route.fulfill({ status: 404 }));
  await page.goto("/login");

  await submitLogin(page, email, password);

  await expect(page.getByRole("alert")).toHaveText(text.broken);
  expect(loads).toBe(2);
  await expect(button(page, text.sessions.logOut)).toBeHidden();
});
