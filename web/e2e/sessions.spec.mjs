import { randomUUID } from "node:crypto";

import {
  button,
  expect,
  heading,
  logIn,
  manage,
  password,
  submitLogin,
  test,
  text,
} from "./fixtures.mjs";

const revokeButtons = (page) =>
  page.getByRole("button", { name: new RegExp(`^${text.sessions.revoke} `) });
const revoked = (page) => page.getByText(text.sessions.states.revoked, { exact: true });

test("a wrong password is refused, and the right one logs in", async ({ page, email }) => {
  await page.goto("/");
  await expect(heading(page, text.login.title)).toBeVisible();

  await submitLogin(page, email, "not the password");
  await expect(page.getByRole("alert")).toHaveText(text.errors.wrong_credentials);

  await submitLogin(page, email, password);
  await expect(heading(page, text.sessions.title)).toBeVisible();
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

  await expect(heading(page, text.sessions.title)).toBeFocused();
  await expect(page).toHaveTitle(text.sessions.tab);
});

test("one session is revoked", async ({ page, email, elsewhere }) => {
  const other = await elsewhere();
  await logIn(page, email);
  await expect(revokeButtons(page)).toHaveCount(1);

  await revokeButtons(page).click();
  await expect(page.getByText(text.sessions.revokeDone)).toBeVisible();
  await expect(page.getByRole("region", { name: text.sessions.title })).toBeFocused();

  await expect(revoked(page)).toHaveCount(1);
  await expect(revokeButtons(page)).toHaveCount(0);
  expect(await other.refresh()).toBe(401);
});

test("everything else is logged out, after a confirmation", async ({ page, email, elsewhere }) => {
  const others = [await elsewhere(), await elsewhere()];
  await logIn(page, email);
  const dialog = page.getByRole("alertdialog");

  await button(page, text.sessions.logOutOthers).click();
  await dialog.getByRole("button", { name: text.sessions.cancel }).click();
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
  await logIn(page, email);
  const current = page.getByLabel(text.password.current, { exact: true });
  const next = page.getByLabel(text.password.new, { exact: true });

  await current.fill("not the password");
  await next.fill(replacement);
  await button(page, text.password.submit).click();
  await expect(page.getByRole("alert")).toHaveText(text.errors.wrong_password);

  await current.fill(password);
  await next.fill("too short");
  await button(page, text.password.submit).click();
  await expect(page.getByRole("alert")).toHaveText(text.errors.weak_password);

  await next.fill(replacement);
  await button(page, text.password.submit).click();
  await expect(page.getByText(text.password.done)).toBeVisible();
  await expect(current).toHaveValue("");
  await expect(revoked(page)).toHaveCount(1);
  expect(await other.refresh()).toBe(401);

  await button(page, text.sessions.logOut).click();
  await submitLogin(page, email, password);
  await expect(page.getByRole("alert")).toHaveText(text.errors.wrong_credentials);
  await submitLogin(page, email, replacement);
  await expect(heading(page, text.sessions.title)).toBeVisible();
});

test("logging out works after the access token has expired", async ({ page, context, email }) => {
  await logIn(page, email);
  // What the browser does by itself after 10 minutes.
  await context.clearCookies({ name: "redthread_access" });

  await button(page, text.sessions.logOut).click();

  await expect(heading(page, text.login.title)).toBeVisible();
  await page.goto("/sessions");
  await expect(heading(page, text.login.title)).toBeVisible();
});

test("a refresh that fails shows the error and stays", async ({ page, context, email }) => {
  await logIn(page, email);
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
