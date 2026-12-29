import { randomUUID } from "node:crypto";

import {
  button,
  expect,
  expectAccessible,
  heading,
  logIn,
  logInToSessions,
  manage,
  openSessions,
  password,
  submitLogin,
  test,
  text,
} from "./fixtures.mjs";

const revokeButtons = (page) =>
  page.getByRole("button", { name: new RegExp(`^${text.sessions.revoke} `) });
const rowOf = (page, words) => page.getByRole("listitem").filter({ hasText: words });
const dialogOf = (page) => page.getByRole("alertdialog");
const revoked = (page) => page.getByText(text.sessions.states.revoked, { exact: true });

test("a wrong password is refused, and the right one logs in", async ({ page, email }) => {
  await page.goto("/");
  // The page's title has the focus, and only a control shows it.
  await expect(heading(page, text.login.title)).toBeFocused();
  await expect(heading(page, text.login.title)).toHaveCSS("outline-style", "none");
  await expectAccessible(page);

  await submitLogin(page, email, "not the password");
  await expect(page.getByRole("alert")).toHaveText(text.errors.wrong_credentials);
  await expectAccessible(page);

  await submitLogin(page, email, password);
  await expect(heading(page, text.projects.title)).toBeVisible();
  await openSessions(page);
  await expect(page.getByText(text.sessions.current, { exact: true })).toBeVisible();
});

test("an admin made by the commands logs in", async ({ page, email }) => {
  const workspace = `Team ${randomUUID()}`;
  manage(["workspace", "create", workspace]);
  manage(["user", "set-role", email, workspace, "admin"]);

  await logIn(page, email);
});

test("logging in works with the keyboard alone", async ({ page, email }) => {
  await page.goto("/login");
  await expect(heading(page, text.login.title)).toBeVisible();

  await page.keyboard.press("Tab");
  await expect(page.getByLabel(text.login.email, { exact: true })).toBeFocused();
  await page.keyboard.type(email);
  await page.keyboard.press("Tab");
  await expect(page.getByLabel(text.login.password, { exact: true })).toBeFocused();
  await page.keyboard.type(password);
  await page.keyboard.press("Enter");

  await expect(heading(page, text.projects.title)).toBeFocused();
  await expect(page).toHaveTitle(text.projects.tab);
});

test("sessions are managed with the keyboard alone", async ({ page, email, elsewhere }) => {
  const other = await elsewhere();
  await logInToSessions(page, email);
  await expect(revokeButtons(page)).toHaveCount(1);
  const dialog = dialogOf(page);

  await page.keyboard.press("Tab");
  await expect(button(page, text.sessions.logOut)).toBeFocused();
  await page.keyboard.press("Tab");
  await expect(button(page, text.theme.names.casebook)).toBeFocused();
  await page.keyboard.press("Tab");
  await expect(button(page, text.motion.names.system)).toBeFocused();
  await page.keyboard.press("Tab");
  await expect(revokeButtons(page)).toBeFocused();
  await page.keyboard.press("Enter");
  await expect(dialog.getByRole("button", { name: text.sessions.revokeKeep })).toBeFocused();
  await page.keyboard.press("Tab");
  await page.keyboard.press("Enter");
  await expect(revoked(page)).toHaveCount(1);
  expect(await other.refresh()).toBe(401);

  await expect(rowOf(page, text.sessions.states.revoked)).toBeFocused();
  await page.keyboard.press("Tab");
  await expect(button(page, text.sessions.logOutOthers)).toBeFocused();
  await page.keyboard.press("Tab");
  await expect(button(page, text.tokens.new)).toBeFocused();
  await page.keyboard.press("Tab");
  await expect(button(page, text.password.submit)).toBeFocused();
  await page.keyboard.press("Enter");
  await expect(page.getByLabel(text.password.current, { exact: true })).toBeFocused();
  await page.keyboard.type(password);
  await page.keyboard.press("Tab");
  await expect(button(page, text.fields.showPassword).first()).toBeFocused();
  await page.keyboard.press("Tab");
  await page.keyboard.type("a different long password");
  await page.keyboard.press("Enter");
  await expect(page.getByText(text.password.done)).toBeVisible();
  await expect(button(page, text.password.submit)).toBeFocused();
});

test("everything is logged out with the keyboard alone", async ({ page, email, elsewhere }) => {
  const other = await elsewhere();
  await logInToSessions(page, email);
  await expect(revokeButtons(page)).toHaveCount(1);
  const others = button(page, text.sessions.logOutOthers);

  for (let presses = 0; presses < 5; presses += 1) {
    // oxlint-disable-next-line no-await-in-loop -- keys are pressed one after another
    await page.keyboard.press("Tab");
  }
  await expect(others).toBeFocused();
  await page.keyboard.press("Enter");
  await expect(
    dialogOf(page).getByRole("button", { name: text.sessions.othersKeep }),
  ).toBeFocused();
  await page.keyboard.press("Tab");
  await page.keyboard.press("Enter");
  await expect(revoked(page)).toHaveCount(1);
  await expect(others).toBeFocused();
  expect(await other.refresh()).toBe(401);

  for (let presses = 0; presses < 3; presses += 1) {
    // oxlint-disable-next-line no-await-in-loop -- the same
    await page.keyboard.press("Shift+Tab");
  }
  await expect(button(page, text.sessions.logOut)).toBeFocused();
  await page.keyboard.press("Enter");
  await expect(heading(page, text.login.title)).toBeFocused();
});

test("on a slow network the focus isn't lost after a revoke", async ({
  page,
  email,
  elsewhere,
}) => {
  await elsewhere();
  await logInToSessions(page, email);
  await expect(revokeButtons(page)).toHaveCount(1);
  await page.route("**/api/sessions", async (route) => {
    // Long after the dialog has faded out.
    await new Promise((resolve) => {
      setTimeout(resolve, 1000);
    });
    await route.continue();
  });

  await revokeButtons(page).click();
  await dialogOf(page).getByRole("button", { name: text.sessions.revoke, exact: true }).click();
  await expect(revoked(page)).toHaveCount(1);
  await expect(rowOf(page, text.sessions.states.revoked)).toBeFocused();
  await expectAccessible(page);
});

test("a revoke that fails says so, also when another one works", async ({
  page,
  email,
  elsewhere,
}) => {
  await elsewhere();
  await elsewhere();
  await logInToSessions(page, email);
  await expect(revokeButtons(page)).toHaveCount(2);
  let fail;
  const failing = new Promise((resolve) => {
    fail = resolve;
  });
  // Only the first one.
  await page.route(
    "**/api/sessions/*/revoke",
    async (route) => {
      await failing;
      await route.fulfill({ status: 500, json: { error: "internal" } });
    },
    { times: 1 },
  );
  const confirm = dialogOf(page).getByRole("button", { name: text.sessions.revoke, exact: true });

  await revokeButtons(page).first().click();
  await confirm.click();
  await expect(dialogOf(page)).toBeHidden();
  await revokeButtons(page).nth(1).click();
  await confirm.click();
  await expect(revoked(page)).toHaveCount(1);
  fail();

  await expect(rowOf(page, text.sessions.revoke).getByRole("alert")).toHaveText(
    text.errors.internal,
  );
  await expect(revokeButtons(page)).toHaveCount(1);
  await expectAccessible(page);
});

test("the focus stays in the row when its session ends behind the dialog", async ({
  page,
  email,
  elsewhere,
}) => {
  const other = await elsewhere();
  await logInToSessions(page, email);
  await revokeButtons(page).click();
  await expect(dialogOf(page)).toBeVisible();

  await other.logOut();
  // The page looks again when someone comes back to it.
  await page.evaluate(() =>
    document.dispatchEvent(new Event("visibilitychange", { bubbles: true })),
  );
  await expect(page.locator("li", { hasText: text.sessions.states.revoked })).toHaveCount(1);
  await page.keyboard.press("Escape");
  await expect(rowOf(page, text.sessions.states.revoked)).toBeFocused();
});

test("the sessions page says when it can't load, and loads again", async ({ page, email }) => {
  await page.route("**/api/sessions", (route) =>
    route.fulfill({ status: 500, json: { error: "internal" } }),
  );
  await logInToSessions(page, email);
  await expect(page.getByRole("alert")).toHaveText(text.errors.internal);
  await expectAccessible(page);

  await page.unroute("**/api/sessions");
  await button(page, text.sessions.retry).press("Enter");
  await expect(page.getByRole("region", { name: text.sessions.list })).toBeFocused();
  await expect(page.getByText(text.sessions.current, { exact: true })).toBeVisible();
  await expectAccessible(page);
});

test("one session is revoked", async ({ page, email, elsewhere }) => {
  const other = await elsewhere();
  await logInToSessions(page, email);
  await expect(revokeButtons(page)).toHaveCount(1);
  await expectAccessible(page);

  await revokeButtons(page).click();
  const dialog = dialogOf(page);
  await expect(dialog.getByRole("button", { name: text.sessions.revokeKeep })).toBeFocused();
  await expectAccessible(page);
  await page.keyboard.press("Escape");
  await expect(dialog).toBeHidden();
  await expect(revokeButtons(page)).toBeFocused();
  expect(await other.refresh()).toBe(204);

  await revokeButtons(page).click();
  await dialog.getByRole("button", { name: text.sessions.revoke, exact: true }).click();
  await expect(page.getByText(text.sessions.revokeDone)).toBeVisible();
  await expect(rowOf(page, text.sessions.states.revoked)).toBeFocused();

  await expect(revoked(page)).toHaveCount(1);
  await expect(revokeButtons(page)).toHaveCount(0);
  expect(await other.refresh()).toBe(401);
});

test("everything else is logged out, after a confirmation", async ({ page, email, elsewhere }) => {
  const others = [await elsewhere(), await elsewhere()];
  await logInToSessions(page, email);
  const dialog = dialogOf(page);

  await button(page, text.sessions.logOutOthers).click();
  await dialog.getByRole("button", { name: text.sessions.othersKeep }).click();
  await expect(dialog).toBeHidden();
  await expect(revokeButtons(page)).toHaveCount(2);

  await button(page, text.sessions.logOutOthers).click();
  await dialog.getByRole("button", { name: text.sessions.othersConfirm }).click();

  await expect(page.getByText(text.sessions.othersDone)).toBeVisible();
  await expect(button(page, text.sessions.logOutOthers)).toBeFocused();
  await expect(revoked(page)).toHaveCount(2);
  expect(await Promise.all(others.map((other) => other.refresh()))).toEqual([401, 401]);
  await page.reload();
  await expect(heading(page, text.sessions.title)).toBeVisible();
});

test("the password is changed", async ({ page, email, elsewhere }) => {
  const other = await elsewhere();
  const replacement = "a different long password";
  await logInToSessions(page, email);
  const current = page.getByLabel(text.password.current, { exact: true });
  const next = page.getByLabel(text.password.new, { exact: true });

  await button(page, text.password.submit).click();
  await expect(current).toBeFocused();
  await current.fill("not the password");
  await next.fill(replacement);
  await button(page, text.password.submit).click();
  await expect(page.getByRole("alert")).toHaveText(text.errors.wrong_password);
  await expect(current).toBeFocused();
  await expectAccessible(page);

  await current.fill(password);
  await next.fill("too short");
  await button(page, text.password.submit).click();
  await expect(page.getByRole("alert")).toHaveText(text.errors.weak_password);
  await expect(next).toBeFocused();
  await expectAccessible(page);

  await next.fill(replacement);
  await button(page, text.password.submit).click();
  await expect(page.getByText(text.password.done)).toBeVisible();
  await expect(current).toHaveCount(0);
  await expect(revoked(page)).toHaveCount(1);
  expect(await other.refresh()).toBe(401);

  await button(page, text.sessions.logOut).click();
  await submitLogin(page, email, password);
  await expect(page.getByRole("alert")).toHaveText(text.errors.wrong_credentials);
  await submitLogin(page, email, replacement);
  await expect(heading(page, text.projects.title)).toBeVisible();
});

test("logging out works after the access token has expired", async ({ page, context, email }) => {
  await logInToSessions(page, email);
  // What the browser does by itself after 10 minutes.
  await context.clearCookies({ name: "redthread_access" });

  await button(page, text.sessions.logOut).click();

  await expect(heading(page, text.login.title)).toBeVisible();
  await page.goto("/sessions");
  await expect(heading(page, text.login.title)).toBeVisible();
});

test("a refresh that fails shows the error and stays", async ({ page, context, email }) => {
  await logInToSessions(page, email);
  await context.clearCookies({ name: "redthread_access" });
  await page.route("**/api/auth/refresh", (route) =>
    route.fulfill({ status: 500, json: { error: "internal" } }),
  );

  await button(page, text.sessions.logOut).click();
  await expect(page.getByRole("alert")).toHaveText(text.errors.internal);
  await expect(heading(page, text.sessions.title)).toBeVisible();

  await page.unroute("**/api/auth/refresh");
  await button(page, text.sessions.logOut).click();
  await expect(heading(page, text.login.title)).toBeVisible();
});

test("a toast doesn't cover the field someone types in, in a small window", async ({
  page,
  email,
  elsewhere,
}) => {
  await elsewhere();
  await logInToSessions(page, email);
  await page.setViewportSize({ width: 900, height: 420 });
  await button(page, text.password.submit).click();
  const field = page.getByLabel(text.password.new, { exact: true });
  await revokeButtons(page).click();
  await dialogOf(page).getByRole("button", { name: text.sessions.revoke, exact: true }).click();
  await expect(dialogOf(page)).toBeHidden();
  await field.focus();

  const toast = page.getByText(text.sessions.revokeDone, { exact: true });
  await expect(toast).toBeVisible();
  await expect(async () => {
    const [covers, covered] = await Promise.all([toast.boundingBox(), field.boundingBox()]);
    expect(covered.y + covered.height).toBeLessThan(covers.y);
  }).toPass({ timeout: 1000 });
});

test("everything about a person fits one screen", async ({ page, email, elsewhere }) => {
  await page.setViewportSize({ width: 1440, height: 900 });
  await elsewhere();
  await logInToSessions(page, email);
  await button(page, text.tokens.new).click();
  await page.getByLabel(text.tokens.name, { exact: true }).fill("Agent on my computer");
  await button(page, text.tokens.create).click();
  // Each agent takes the setup in a form of its own.
  await page.evaluate(() => {
    navigator.clipboard.writeText = async (copied) => {
      document.body.dataset.copied = copied;
    };
  });
  const { agent, agents, copySetup } = text.tokens;
  const gives = async (which, form) => {
    await page.getByRole("combobox", { name: agent }).click();
    await page.getByRole("option", { name: agents[which].name }).click();
    await expect(page.getByText(agents[which].hint)).toBeVisible();
    await button(page, copySetup).click();
    await expect(page.locator("body")).toHaveAttribute("data-copied", form);
  };
  await gives("claude", /^claude mcp add --transport http .* "Authorization: Bearer redthread_/u);
  await gives("cursor", /"mcpServers"[^]*"Authorization": "Bearer redthread_/u);
  await gives("vscode", /"servers"[^]*"type": "http"/u);
  await gives("codex", /^\[mcp_servers\.redthread\]\nurl = "http/u);
  await button(page, text.tokens.done).click();
  await expect(revokeButtons(page)).toHaveCount(2);
  await expectAccessible(page);
  await page.evaluate(() => {
    scrollTo(0, 0);
  });
  const last = await button(page, text.password.submit).boundingBox();
  expect(last.y + last.height).toBeLessThan(900);
});
