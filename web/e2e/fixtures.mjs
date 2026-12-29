/* What every browser test gets: a person of its own, an address of its own, and a failure if a
   page breaks its content security policy. */
// oxlint-disable no-empty-pattern -- Playwright reads what a fixture needs from this pattern
import { execFileSync } from "node:child_process";
import { randomInt, randomUUID } from "node:crypto";

import { AxeBuilder } from "@axe-core/playwright";
import { test as base, expect } from "@playwright/test";

import { text } from "../src/text/en.ts";

export { expect, text };
export const password = "correct horse battery staple";
const otherBrowser = "Mozilla/5.0 (Windows NT 10.0; rv:140.0) Gecko/20100101 Firefox/140.0";

/** Runs one of the binary's own commands, as an operator would. */
export function manage(args, input = "") {
  execFileSync(process.env.E2E_BINARY, args, {
    input,
    env: { DATABASE_URL: process.env.E2E_DATABASE_URL },
    stdio: ["pipe", "ignore", "pipe"],
  });
}

export const test = base.extend({
  // Failed logins are counted per address, so tests must not share one.
  address: async ({}, use) => {
    await use(`10.${randomInt(256)}.${randomInt(256)}.${randomInt(1, 255)}`);
  },

  // Made by the binary's own command, like any user.
  email: async ({}, use) => {
    const email = `e2e-${randomUUID()}@example.com`;
    manage(["user", "add", email], `${password}\n`);
    await use(email);
  },

  violations: [
    async ({}, use) => {
      const violations = [];
      await use(violations);
      expect(violations, "the content security policy was broken").toEqual([]);
    },
    { auto: true },
  ],

  context: async ({ context, address, violations }, use) => {
    await context.setExtraHTTPHeaders({ "X-Forwarded-For": address });
    await context.exposeFunction("reportViolation", (violation) => violations.push(violation));
    await context.addInitScript(() => {
      document.addEventListener("securitypolicyviolation", (event) => {
        void window.reportViolation(`${event.violatedDirective} ${event.blockedURI}`);
      });
    });
    await use(context);
  },

  // The same person, logged in from somewhere else.
  elsewhere: async ({ playwright, baseURL, address, email }, use) => {
    const opened = [];
    await use(async () => {
      const session = await playwright.request.newContext({
        baseURL,
        extraHTTPHeaders: {
          Origin: baseURL,
          "User-Agent": otherBrowser,
          "X-Forwarded-For": address,
        },
      });
      opened.push(session);
      const reply = await session.post("/api/auth/login", { data: { email, password } });
      expect(reply.status()).toBe(204);
      return {
        /** 204 while the session lives, 401 once it has ended. */
        refresh: async () => (await session.post("/api/auth/refresh")).status(),
        logOut: () => session.post("/api/auth/logout"),
      };
    });
    await Promise.all(opened.map((session) => session.dispose()));
  },
});

/** Fails on anything the accessibility check finds on the page, or in one part of it, against WCAG A and AA. */
export async function expectAccessible(page, without = [], inside = "html") {
  // Halfway through a fade, every colour is wrong.
  await page.evaluate(() =>
    Promise.all(
      document
        .getAnimations()
        .filter((animation) => animation.effect.getComputedTiming().endTime !== Infinity)
        .map((animation) => animation.finished.catch(() => {})),
    ),
  );
  const { violations } = await new AxeBuilder({ page })
    .include(inside)
    .withTags(["wcag2a", "wcag2aa", "wcag21a", "wcag21aa", "wcag22aa", "best-practice"])
    // In Safari, Base UI puts these at both ends of a dialog to keep VoiceOver inside. They pass the
    // focus on at once, so nobody lands on one.
    .exclude("[data-base-ui-focus-guard]")
    .disableRules(without)
    .analyze();
  const found = violations.map(
    ({ id, nodes }) => `${id}: ${nodes.map(({ html }) => html).join(", ")}`,
  );
  expect(found, "the accessibility check found something").toEqual([]);
}

export const heading = (page, name) => page.getByRole("heading", { name, exact: true });
export const button = (page, name) => page.getByRole("button", { name, exact: true });

export async function submitLogin(page, email, secret) {
  await page.getByLabel(text.login.email, { exact: true }).fill(email);
  await page.getByLabel(text.login.password, { exact: true }).fill(secret);
  await button(page, text.login.submit).click();
}

export async function logIn(page, email) {
  await page.goto("/login");
  await submitLogin(page, email, password);
  await expect(heading(page, text.projects.title)).toBeVisible();
}

export async function openSessions(page) {
  await page.getByRole("link", { name: text.bar.you, exact: true }).click();
  await expect(heading(page, text.sessions.title)).toBeFocused();
}

export async function logInToSessions(page, email) {
  await logIn(page, email);
  await openSessions(page);
}

/** A small JTL. */
export const jtl = (name, lines) => ({
  name,
  mimeType: "text/plain",
  buffer: Buffer.from(`timeStamp,elapsed,label,threadName,success\n${lines.join("\n")}\n`),
});

/** The files of a run. The limits further down take a file too. */
export const choose = (page, ...files) =>
  page.locator("input[type=file][multiple]").setInputFiles(files);

/** Fills in the limits from a YAML file. Picks it as someone would, because the files of the run are
 *  chosen on the same page. */
export async function fillFrom(page, file) {
  const picker = page.waitForEvent("filechooser");
  await button(page, text.results.sla.file).click();
  await (await picker).setFiles([file]);
}

/** One of the two parts of a run's page, "happened" or "files". It stays from then on. */
export const openTab = (page, part) =>
  page.getByRole("tab", { name: new RegExp(`^${text.results.tabs[part]}`, "u") }).click();

/** Lands on a run without files. */
export async function openRun(page, email) {
  const workspace = `Team ${randomUUID()}`;
  manage(["workspace", "create", workspace]);
  manage(["user", "set-role", email, workspace, "edit"]);
  await logIn(page, email);
  const made = async (url, data) => {
    const reply = await page.request.post(url, {
      data,
      headers: { Origin: new URL(page.url()).origin },
    });
    expect(reply.status()).toBe(201);
    return (await reply.json()).id;
  };
  const [{ id }] = await (await page.request.get("/api/workspaces")).json();
  const project = await made(`/api/workspaces/${id}/projects`, { name: "Webshop" });
  const campaign = await made(`/api/projects/${project}/campaigns`, { name: "Checkout Q3" });
  const run = await made(`/api/campaigns/${campaign}/runs`, { name: null, kind: null });
  await page.goto(`/runs/${run}`);
  await expect(heading(page, "Run 1")).toBeVisible();
  return run;
}
