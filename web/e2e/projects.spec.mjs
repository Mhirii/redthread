/* Projects, campaigns and runs, by keyboard and as someone who may only look. */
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

const link = (page, name) => page.getByRole("link", { name, exact: true });
const field = (page, name) => page.getByLabel(name, { exact: true });

/** A workspace of its own for each test, where this person has a role. */
function workspaceFor(email, role) {
  const workspace = `Team ${randomUUID()}`;
  manage(["workspace", "create", workspace]);
  if (role) manage(["user", "set-role", email, workspace, role]);
  return workspace;
}

/** Fills in a name and sends it, without the mouse. */
async function nameIt(page, label, name) {
  await field(page, label).focus();
  await page.keyboard.type(name);
  await page.keyboard.press("Enter");
}

test("a project, a campaign and a run are made with the keyboard alone", async ({
  page,
  email,
}) => {
  workspaceFor(email, "edit");
  await logIn(page, email);
  await expect(page.getByText(text.projects.empty)).toBeVisible();
  await expectAccessible(page);

  await nameIt(page, text.projects.name, "Webshop");
  await expect(heading(page, "Webshop")).toBeFocused();
  await expect(page).toHaveTitle(text.campaigns.tab.replace("{name}", "Webshop"));
  await expect(page.getByText(text.campaigns.empty)).toBeVisible();
  await expectAccessible(page);

  await nameIt(page, text.campaigns.name, "Checkout Q3");
  await expect(heading(page, "Checkout Q3")).toBeFocused();
  await expect(page.getByText(text.runs.empty)).toBeVisible();
  await expectAccessible(page);

  await button(page, text.runs.new).focus();
  await page.keyboard.press("Enter");
  await expect(heading(page, "Run 1")).toBeFocused();
  await expectAccessible(page);

  await field(page, text.runs.name).focus();
  await page.keyboard.type("Before the index");
  await page.keyboard.press("Tab");
  // The chosen one has the group's Tab stop, and the arrows go on from there.
  await page.keyboard.press("ArrowRight");
  await page.keyboard.press("Space");
  await button(page, text.runs.save).focus();
  await page.keyboard.press("Enter");
  await expect(heading(page, "Before the index")).toBeVisible();
  // The new name also names the tab, and the focus stays on the button.
  await expect(page).toHaveTitle(text.runs.tab.replace("{name}", "Before the index"));
  await expect(button(page, text.runs.save)).toBeFocused();

  await page.reload();
  await expect(field(page, text.runs.name)).toHaveValue("Before the index");
  await expect(button(page, text.runs.kinds.baseline)).toHaveAttribute("aria-pressed", "true");

  await link(page, "Checkout Q3").press("Enter");
  await expect(link(page, "Before the index")).toBeVisible();
  await expect(page.getByText(text.runs.noFiles)).toBeVisible();
  await expect(page.getByText(/^Run 1, Baseline\. Made on /)).toBeVisible();
  await expectAccessible(page);

  await link(page, "Webshop").press("Enter");
  await link(page, text.projects.title).press("Enter");
  await expect(page.getByText(/^1 campaign\. Last run on /)).toBeVisible();
  await expectAccessible(page);
});

test("a name is changed in its row, and a taken one says so", async ({ page, email }) => {
  workspaceFor(email, "edit");
  await logIn(page, email);
  for (const name of ["Webshop", "Back office"]) {
    // oxlint-disable-next-line no-await-in-loop -- one after the other, as a person would
    await nameIt(page, text.projects.name, name);
    // oxlint-disable-next-line no-await-in-loop -- one after the other, as a person would
    await expect(heading(page, name)).toBeVisible();
    // oxlint-disable-next-line no-await-in-loop -- one after the other, as a person would
    await link(page, text.projects.title).click();
  }
  await field(page, text.projects.name).fill("Webshop");
  await button(page, text.projects.create).click();
  await expect(page.getByRole("alert")).toHaveText(text.errors.name_taken);
  await expect(field(page, text.projects.name)).toBeFocused();
  await expectAccessible(page);
  await page.reload();

  const rename = button(page, text.names.renameWhat.replace("{name}", "Back office"));
  await rename.focus();
  await page.keyboard.press("Enter");
  const name = field(page, text.names.newName);
  await expect(name).toBeFocused();
  await expect(name).toHaveValue("Back office");
  await page.keyboard.type("Webshop");
  await button(page, text.names.save).focus();
  await page.keyboard.press("Enter");
  await expect(page.getByRole("alert")).toHaveText(text.errors.name_taken);
  await expect(name).toBeFocused();
  await expectAccessible(page);

  await page.keyboard.type("Warehouse");
  await page.keyboard.press("Enter");
  await expect(link(page, "Warehouse")).toBeVisible();
  await expect(link(page, "Back office")).toBeHidden();
  await expect(button(page, text.names.renameWhat.replace("{name}", "Warehouse"))).toBeFocused();
});

test("a viewer sees names and can change nothing", async ({ page, email }) => {
  const workspace = workspaceFor(email, "edit");
  await logIn(page, email);
  await nameIt(page, text.projects.name, "Webshop");
  await nameIt(page, text.campaigns.name, "Checkout Q3");
  await button(page, text.runs.new).click();
  await expect(heading(page, "Run 1")).toBeVisible();
  const run = page.url();
  await link(page, "Checkout Q3").click();
  await expect(link(page, "Run 1")).toBeVisible();
  const campaign = page.url();
  manage(["user", "set-role", email, workspace, "view"]);

  await page.goto("/projects");
  await expect(page.getByText("1 campaign.", { exact: true })).toBeVisible();
  await expect(page.getByRole("textbox")).toHaveCount(0);
  await expect(page.getByRole("button")).toHaveCount(0);
  await expectAccessible(page);

  await link(page, "Webshop").click();
  await expect(page.getByText("Checkout Q3", { exact: true })).toBeVisible();
  await expect(link(page, "Checkout Q3")).toHaveCount(0);
  await expect(page.getByText(text.campaigns.notPublished)).toBeVisible();
  await expectAccessible(page);

  for (const address of [run, campaign]) {
    // oxlint-disable-next-line no-await-in-loop -- one page after the other
    await page.goto(address);
    // oxlint-disable-next-line no-await-in-loop -- one page after the other
    await expect(heading(page, text.notFound.title)).toBeVisible();
  }
});

test("someone without any role is told so", async ({ page, email }) => {
  await logIn(page, email);
  await expect(page.getByText(text.projects.nothingForYou)).toBeVisible();
  await expect(page.getByRole("textbox")).toHaveCount(0);
  await expectAccessible(page);
});

test("a project is made in the workspace that was chosen", async ({ page, email }) => {
  const [one, other] = [workspaceFor(email, "edit"), workspaceFor(email, "admin")];
  await logIn(page, email);
  await field(page, text.projects.name).fill("Webshop");
  const names = page.getByRole("group", { name: text.projects.workspace });
  await names.getByRole("button", { name: other }).click();
  await button(page, text.projects.create).click();
  await expect(heading(page, "Webshop")).toBeVisible();
  await link(page, text.projects.title).click();
  await expect(page.getByText(`0 campaigns. In ${other}.`, { exact: true })).toBeVisible();
  await expect(page.getByText(`In ${one}.`)).toHaveCount(0);
});

/** What the browser does when someone comes back to the page. */
const comeBack = (page) =>
  page.evaluate(() => document.dispatchEvent(new Event("visibilitychange", { bubbles: true })));

test("what is typed survives a break in the network, and a colleague's change", async ({
  page,
  email,
}) => {
  workspaceFor(email, "edit");
  await logIn(page, email);
  await nameIt(page, text.projects.name, "Webshop");
  await expect(heading(page, "Webshop")).toBeVisible();
  await field(page, text.campaigns.name).fill("Checkout");
  const failed = page.waitForEvent("requestfailed");
  await page.route("**/api/projects/*", (route) => route.abort());
  await comeBack(page);
  await failed;
  await expect(field(page, text.campaigns.name)).toHaveValue("Checkout");
  await page.unroute("**/api/projects/*");
  await button(page, text.campaigns.create).click();
  await expect(heading(page, "Checkout")).toBeVisible();

  await button(page, text.runs.new).click();
  await expect(heading(page, "Run 1")).toBeVisible();
  await field(page, text.runs.name).fill("Before the index");
  const run = new URL(page.url()).pathname;
  const headers = { Origin: new URL(page.url()).origin };
  const data = { name: null, kind: "load" };
  expect((await page.request.put(`/api${run}`, { data, headers })).status()).toBe(200);
  await comeBack(page);
  await expect(button(page, text.runs.kinds.load)).toHaveAttribute("aria-pressed", "true");
  await button(page, text.runs.save).click();
  await expect(heading(page, "Before the index")).toBeVisible();
  await expect(page.getByText(/^Run 1, Load\. Made on /)).toBeVisible();
});

test("a page that couldn't load comes back with one press", async ({ page, email }) => {
  workspaceFor(email, "edit");
  await logIn(page, email);
  await nameIt(page, text.projects.name, "Webshop");
  await expect(heading(page, "Webshop")).toBeVisible();
  await page.route("**/api/projects/**", (route) => route.abort());
  await page.reload();
  await expect(heading(page, text.campaigns.broken)).toBeVisible();
  await expect(page.getByRole("alert")).toHaveText(text.errors.unreachable);
  await expectAccessible(page);
  await page.unroute("**/api/projects/**");
  await button(page, text.loading.retry).press("Enter");
  await expect(heading(page, "Webshop")).toBeFocused();
});

test("a long word in a name fits a small window", async ({ page, email }) => {
  const word = "Weihnachtsgeschäftslastspitzentest".repeat(4);
  await page.setViewportSize({ width: 390, height: 844 });
  workspaceFor(email, "edit");
  await logIn(page, email);
  const fits = async () =>
    expect(await page.evaluate(() => document.documentElement.scrollWidth)).toBe(390);
  await nameIt(page, text.projects.name, word);
  await expect(heading(page, word)).toBeVisible();
  await fits();
  await nameIt(page, text.campaigns.name, word);
  await expect(heading(page, word)).toBeVisible();
  await fits();
  await button(page, text.runs.new).click();
  await nameIt(page, text.runs.name, word);
  await expect(heading(page, word)).toBeVisible();
  await fits();
});
