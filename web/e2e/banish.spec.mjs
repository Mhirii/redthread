/* Banishing a project, bringing it back and obliterating it, by keyboard. */
import { randomUUID } from "node:crypto";

import {
  button,
  expect,
  expectAccessible,
  heading,
  logIn,
  manage,
  test,
  text,
} from "./fixtures.mjs";

const words = text.deletion;
const NAME = "Checkout Q3";
const named = (line) => line.replaceAll("{name}", NAME);
const link = (page, name) => page.getByRole("link", { name, exact: true });
const typedName = (page) => page.getByLabel(words.typeName, { exact: true });

/** Lands on the page of a new project, in a workspace where this person has a role. */
async function openProject(page, email, role) {
  const workspace = `Team ${randomUUID()}`;
  manage(["workspace", "create", workspace]);
  manage(["user", "set-role", email, workspace, role]);
  await logIn(page, email);
  await button(page, text.projects.new).press("Enter");
  await page.getByLabel(text.projects.name, { exact: true }).fill(NAME);
  await page.keyboard.press("Enter");
  await expect(heading(page, NAME)).toBeFocused();
}

async function banish(page) {
  await button(page, words.banish).press("Enter");
  await expect(button(page, words.banishKeep)).toBeFocused();
  await button(page, words.banishConfirm).press("Enter");
  await expect(heading(page, text.projects.title)).toBeFocused();
}

/** Opens the dialog and types the name into it. */
async function obliterate(page, by) {
  await by.press("Enter");
  await expect(typedName(page)).toBeFocused();
  await page.keyboard.type(NAME);
  await page.keyboard.press("Enter");
}

test("a project is banished and comes back", async ({ page, email }) => {
  await openProject(page, email, "admin");
  const address = page.url();
  await expectAccessible(page);

  const by = button(page, words.banish);
  await by.press("Enter");
  await expect(heading(page, named(words.banishTitle))).toBeVisible();
  await expectAccessible(page);
  await page.keyboard.press("Escape");
  await expect(by).toBeFocused();

  await banish(page);
  await expect(page.getByText(named(words.banished), { exact: true })).toBeVisible();
  await expect(link(page, NAME)).toHaveCount(0);
  await expect(heading(page, words.list)).toBeVisible();
  await expect(page.getByText(/^30 days left\./)).toBeVisible();
  await expectAccessible(page);
  await page.goto(address);
  await expect(heading(page, text.notFound.title)).toBeVisible();

  await page.goto("/projects");
  await button(page, named(words.bringBackWhat)).press("Enter");
  await expect(page.getByText(named(words.broughtBack), { exact: true })).toBeVisible();
  await expect(link(page, NAME)).toBeVisible();
  await expect(heading(page, words.list)).toHaveCount(0);
  await expect(heading(page, text.projects.title)).toBeFocused();
  await page.goto(address);
  await expect(heading(page, NAME)).toBeVisible();
});

test("a project is obliterated, only with its exact name", async ({ page, email }) => {
  await openProject(page, email, "admin");
  const address = page.url();
  const by = button(page, words.obliterate);
  await by.press("Enter");
  await expect(typedName(page)).toBeFocused();
  await expect(page.getByText(/^This permanently deletes 0 runs, 0 cards and /)).toBeVisible();
  const confirm = button(page, words.obliterateConfirm);
  await expect(confirm).toBeDisabled();
  await page.keyboard.type(NAME.toLowerCase());
  await expect(confirm).toBeDisabled();
  await page.keyboard.press("Enter");
  await expect(typedName(page)).toBeVisible();
  await expectAccessible(page);
  await page.keyboard.press("Escape");
  await expect(by).toBeFocused();

  await obliterate(page, by);
  await expect(heading(page, words.done)).toBeVisible();
  const lines = Object.values(words.lastWords).map(named);
  const said = await page.getByRole("alertdialog").getByRole("paragraph").textContent();
  expect(lines).toContain(said);
  await expect(button(page, words.close)).toBeFocused();
  await expectAccessible(page);
  await page.keyboard.press("Enter");
  await expect(heading(page, text.projects.title)).toBeFocused();
  await expect(page.getByText(NAME)).toHaveCount(0);
  await page.goto(address);
  await expect(heading(page, text.notFound.title)).toBeVisible();
});

test("a banished project is obliterated, and a failure is said plainly", async ({
  page,
  email,
}) => {
  await openProject(page, email, "admin");
  await banish(page);
  // Nothing on the page can make the storage fail.
  await page.route("**/api/projects/*/obliteration", (route) =>
    route.request().method() === "GET"
      ? route.fulfill({ json: { state: "failed", left: { files: 3, rows: 12 } } })
      : route.continue(),
  );
  await obliterate(page, button(page, named(words.obliterateWhat)));
  await expect(page.getByRole("alert")).toHaveText(
    `${words.failed}The project stays hidden and we will try again. Details: 3 files and 12 database entries are left.`,
  );
  for (const line of Object.values(words.lastWords)) {
    // oxlint-disable-next-line no-await-in-loop -- one line after the other
    await expect(page.getByText(named(line), { exact: true })).toHaveCount(0);
  }
  await expectAccessible(page);
  await button(page, words.close).press("Enter");
  await expect(heading(page, text.projects.title)).toBeFocused();
  await expect(heading(page, words.list)).toHaveCount(0);
});

test("an editor can do neither", async ({ page, email }) => {
  await openProject(page, email, "edit");
  await expect(heading(page, text.campaigns.new)).toBeVisible();
  await expect(heading(page, words.title)).toHaveCount(0);
  await expect(button(page, words.banish)).toHaveCount(0);
  await expect(button(page, words.obliterate)).toHaveCount(0);
});
