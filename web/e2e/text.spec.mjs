/* The lines an operator replaces, with a server of its own, and the About page. */
import { execFileSync, spawn } from "node:child_process";
import { writeFileSync } from "node:fs";
import { createInterface } from "node:readline";

import { ANSWER_WAITS } from "../src/theme/times.ts";
import {
  expect,
  expectAccessible,
  heading,
  logIn,
  openSessions,
  password,
  submitLogin,
  test,
  text,
} from "./fixtures.mjs";

const hostile = `<img src=x onerror="window.ran = true"></script>"'&amp;`;

/** Starts the same binary with this file, and gives its address. */
async function serverWith(lines, file) {
  writeFileSync(file, JSON.stringify(lines));
  const server = spawn(process.env.E2E_BINARY, ["server"], {
    stdio: ["ignore", "pipe", "ignore"],
    env: {
      DATABASE_URL: process.env.E2E_DATABASE_URL,
      JWT_KEY: "only for this test, nothing to protect",
      API_PORT: "0",
      PUBLIC_URL: "http://localhost:4000",
      TEXT_FILE: file,
      // Nothing here needs a file, so nobody contacts it.
      S3_BUCKET: "not-used",
      S3_ACCESS_KEY_ID: "not-used",
      S3_SECRET_ACCESS_KEY: "not-used",
    },
  });
  for await (const line of createInterface({ input: server.stdout })) {
    const { message, address } = JSON.parse(line);
    if (message === "listening") return { server, url: `http://${address}` };
  }
  throw new Error("the server stopped before it was listening");
}

test("an operator's lines show without a rebuild, as text and nothing else", async ({
  page,
}, testInfo) => {
  const { server, url } = await serverWith(
    {
      "login.title": "Welcome to the bureau",
      "login.email": hostile,
      "login.submit": 7,
      "login.gone": "Never seen",
    },
    testInfo.outputPath("text.json"),
  );
  try {
    await page.goto(`${url}/login`);
    await expect(heading(page, "Welcome to the bureau")).toBeVisible();
    await expect(page.getByLabel(hostile, { exact: true })).toBeVisible();
    await expect(page.getByRole("button", { name: text.login.submit, exact: true })).toBeVisible();
    expect(await page.evaluate(() => [window.ran, document.querySelector("img")])).toEqual([
      undefined,
      null,
    ]);
    await expectAccessible(page);
  } finally {
    server.kill();
  }
});

async function tab(page, times) {
  for (let pressed = 0; pressed < times; pressed += 1) {
    // oxlint-disable-next-line no-await-in-loop -- keys are pressed one after another
    await page.keyboard.press("Tab");
  }
}

test("the About page shows the version and the licences, by keyboard alone", async ({ page }) => {
  await page.goto("/login");
  await expect(heading(page, text.login.title)).toBeFocused();
  // Email, password, the eye, the button, then the link.
  await tab(page, 5);
  await expect(page.getByRole("link", { name: text.about.link })).toBeFocused();
  await page.keyboard.press("Enter");
  await expect(heading(page, text.about.title)).toBeFocused();
  await expect(page).toHaveTitle(text.about.tab);
  const version = execFileSync(process.env.E2E_BINARY, ["--version"], { encoding: "utf8" });
  await expect(
    page.getByText(text.about.version.replace("{version}", version.trim().split(" ").at(-1)), {
      exact: true,
    }),
  ).toBeVisible();

  const licences = page.getByText("SIL OPEN FONT LICENSE Version 1.1", { exact: false });
  // Two of Casebook, and three of the four of Detective. Special Elite has the Apache licence.
  await expect(licences).toHaveCount(5);
  await expect(page.locator("summary")).toHaveCount(6);
  await expect(licences.first()).toBeHidden();
  // The page's heading has the focus, and the first licence comes next.
  await tab(page, 1);
  await expect(page.locator("summary").first()).toBeFocused();
  await expect(page.locator("summary").first()).toHaveCSS("outline-width", "3px");
  await page.keyboard.press("Enter");
  await expect(licences.first()).toBeVisible();
  await expectAccessible(page);

  await tab(page, 7);
  await expect(page.getByRole("link", { name: text.about.back })).toBeFocused();
  await page.keyboard.press("Enter");
  await expect(heading(page, text.login.title)).toBeVisible();
});

test("the licences of the packages open in the browser, by keyboard too", async ({ page }) => {
  await page.goto("/about");
  await page.getByRole("link", { name: text.about.packageLicences }).focus();
  const opened = page.waitForResponse(/\/assets\/licences-[^/]+\.txt$/);
  await page.keyboard.press("Enter");
  expect((await opened).headers()["content-type"]).toBe("text/plain; charset=utf-8");
  await expect(page.locator("body")).toContainText("tailwindcss");
  await page.goBack();
  await expect(heading(page, text.about.title)).toBeVisible();
});

test("the You page leads to the About page and back", async ({ page, email }) => {
  await logIn(page, email);
  await openSessions(page);
  await page.getByRole("link", { name: text.about.link }).click();
  await expect(heading(page, text.about.title)).toBeVisible();
  await page.getByRole("link", { name: text.about.back }).click();
  await expect(heading(page, text.projects.title)).toBeVisible();
});

test("a login that never gets an answer says so, and can be tried again", async ({
  page,
  email,
}) => {
  await page.clock.install();
  await page.goto("/login");
  await page.route("**/api/auth/login", () => {}, { times: 1 });
  await submitLogin(page, email, password);
  await expect(page.getByRole("button", { name: text.login.submit })).toHaveAttribute(
    "aria-busy",
    "true",
  );
  await page.clock.runFor(ANSWER_WAITS);
  await expect(page.getByRole("alert")).toHaveText(text.errors.unreachable);
  await submitLogin(page, email, password);
  await expect(heading(page, text.projects.title)).toBeVisible();
});
