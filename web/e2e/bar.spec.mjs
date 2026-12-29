/* The bar on every page: from runs to board to report by keyboard, and with long names. */
import { randomUUID } from "node:crypto";

import { expect, heading, logIn, manage, test, text } from "./fixtures.mjs";

const words = text.bar;
const LONG = "Weihnachtsgeschäftslastspitzentest".repeat(4);

test.use({ viewport: { width: 1024, height: 768 }, contextOptions: { reducedMotion: "reduce" } });

const pages = (page) => page.getByRole("navigation", { name: words.campaign });
const to = (page, name) => pages(page).getByRole("link", { name, exact: true });

/** Neither the page nor the bar is wider than the window. */
async function fits(page) {
  const widths = await page
    .locator("header")
    .first()
    .evaluate((bar) => ({
      page: document.documentElement.scrollWidth,
      bar: bar.scrollWidth - bar.clientWidth,
    }));
  expect(widths).toEqual({ page: 1024, bar: 0 });
}

test("runs, board and report are walked by keyboard, with long names", async ({ page, email }) => {
  const workspace = `Team ${randomUUID()}`;
  manage(["workspace", "create", workspace]);
  manage(["user", "set-role", email, workspace, "edit"]);
  await logIn(page, email);
  const made = async (url, data) => {
    const headers = { Origin: new URL(page.url()).origin };
    const reply = await page.request.post(url, { data, headers });
    expect(reply.status()).toBe(201);
    return (await reply.json()).id;
  };
  const [{ id }] = await (await page.request.get("/api/workspaces")).json();
  const project = await made(`/api/workspaces/${id}/projects`, { name: LONG });
  const campaign = await made(`/api/projects/${project}/campaigns`, { name: LONG });

  await page.goto(`/campaigns/${campaign}`);
  await expect(heading(page, LONG)).toBeFocused();
  await expect(to(page, words.runs)).toHaveAttribute("aria-current", "page");
  await fits(page);

  await to(page, words.board).press("Enter");
  await expect(page.getByText(text.board.empty)).toBeVisible();
  await expect(to(page, words.board)).toHaveAttribute("aria-current", "page");
  await expect(to(page, words.runs)).not.toHaveAttribute("aria-current", "page");
  await fits(page);

  await to(page, words.report).press("Enter");
  await expect(heading(page, words.report)).toBeVisible();
  await expect(to(page, words.report)).toHaveAttribute("aria-current", "page");
  await fits(page);

  // Back again by the Tab key alone.
  await to(page, words.runs).focus();
  await page.keyboard.press("Tab");
  await expect(to(page, words.board)).toBeFocused();
  await page.keyboard.press("Shift+Tab");
  await page.keyboard.press("Enter");
  await expect(heading(page, LONG)).toBeFocused();
  await expect(to(page, words.runs)).toHaveAttribute("aria-current", "page");

  await page.getByRole("link", { name: words.you, exact: true }).press("Enter");
  await expect(heading(page, text.sessions.title)).toBeFocused();
  await fits(page);
});
