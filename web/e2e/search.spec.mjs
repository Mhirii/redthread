/* The search in a project, from a word to the open card. */
import { randomUUID } from "node:crypto";

import { expect, expectAccessible, openRun, test, text } from "./fixtures.mjs";

const words = text.search;
const wide = () => document.documentElement.scrollWidth - innerWidth;

test("a word leads to the card and to the file that have it", async ({ page, email }) => {
  const run = await openRun(page, email);
  const headers = { Origin: new URL(page.url()).origin };
  const [{ id: project }] = await (await page.request.get("/api/projects")).json();
  const campaigns = await page.request.get(`/api/projects/${project}/campaigns`);
  const [{ id: campaign }] = await campaigns.json();
  const file = await page.request.post(`/api/runs/${run}/files`, {
    headers,
    data: {
      name: "pool-metrics.csv",
      size: 4,
      injector: null,
      settings: { timezone: null, date_order: null, row_time: "start", accept_broken: false },
    },
  });
  expect(file.status(), await file.text()).toBe(201);
  const [home, card] = [randomUUID(), randomUUID()];
  const content = {
    title: "Connections run out",
    body: "All 50 connections of HikariPool were taken.",
    by_person: [],
    kind: { type: "note" },
  };
  const ops = [
    { type: "add_problem", id: home, name: "Slow checkout", place: null },
    {
      type: "add_node",
      id: card,
      home: { problem: home, place: null },
      level: "internal",
      content,
    },
  ];
  const changed = await page.request.post(`/api/campaigns/${campaign}/board/changes`, {
    headers,
    data: { batch: randomUUID(), ops },
  });
  expect(changed.status(), await changed.text()).toBe(200);

  await page.goto(`/projects/${project}`);
  const field = page.getByRole("searchbox", { name: words.label });
  await field.fill("heap pool");
  await expect(page.getByText(words.nothing)).toBeVisible();
  await field.fill("pool");
  const found = page.getByRole("list", { name: words.results });
  await expect(found.getByRole("listitem")).toHaveCount(2);
  await expect(found.locator("mark")).toHaveText(["Pool"]);
  await expect(page).toHaveURL(new RegExp(`/projects/${project}$`, "u"));
  await expectAccessible(page);

  await page.setViewportSize({ width: 375, height: 812 });
  expect(await page.evaluate(wide)).toBeLessThanOrEqual(0);
  await page.setViewportSize({ width: 1280, height: 800 });

  await field.focus();
  await page.keyboard.press("Tab");
  await expect(found.getByRole("link", { name: content.title })).toBeFocused();
  await page.keyboard.press("Enter");
  await expect(page).toHaveURL(new RegExp(`/campaigns/${campaign}/board\\?card=${card}$`, "u"));
  const close = page.getByRole("button", { name: text.board.panel.close, exact: true });
  await expect(close).toBeVisible();
  await page.keyboard.press("Escape");
  await expect(close).toBeHidden();

  await page.goBack();
  await field.fill("pool");
  await found.getByRole("link", { name: "pool-metrics.csv" }).press("Enter");
  await expect(page).toHaveURL(new RegExp(`/runs/${run}$`, "u"));
});
