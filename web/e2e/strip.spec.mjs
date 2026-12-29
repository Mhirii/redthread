/* The whole test of a run above its board. */
import { randomUUID } from "node:crypto";
import { readFileSync } from "node:fs";
import path from "node:path";

import {
  button,
  choose,
  expect,
  expectAccessible,
  openRun,
  openTab,
  test,
  text,
} from "./fixtures.mjs";

const { put, sla } = text.results;
const { strip, allRuns, keys } = text.board;
const scenario = (what) =>
  readFileSync(path.join(process.env.E2E_SCENARIOS, "login-cascade", what));
const file = (name) => ({ name, mimeType: "text/plain", buffer: scenario(name) });

test.use({ viewport: { width: 1440, height: 900 }, contextOptions: { reducedMotion: "reduce" } });

test("the whole test of a run is above the board, and its bars lead to their cards", async ({
  page,
  email,
}) => {
  test.slow();
  const run = await openRun(page, email);
  await choose(page, file("script.jmx"), file("results.jtl"));
  await expect(page.getByText(put.sla)).toBeVisible({ timeout: 20_000 });
  await openTab(page, "files");
  await page.getByLabel(sla.fields.p90).fill("2000");
  await page.getByLabel(sla.fields.failed).fill("1");
  await button(page, sla.save).click();
  await expect(page.getByText(put.ready)).toBeVisible({ timeout: 20_000 });
  const { result } = await (await page.request.get(`/api/runs/${run}/analysis`)).json();
  await button(page, put.button).click();
  await expect(page).toHaveURL(/\/campaigns\/[^/]+\/board/u);
  await expect(page.locator(".react-flow .card")).toHaveCount(1);

  // Four more that a person added, one of them without a time.
  const found = await (await page.request.get(`/api/runs/${run}`)).json();
  const home = randomUUID();
  const start = result.phases[0].phase.window.start;
  const added = (title, minute) => ({
    type: "add_node",
    id: randomUUID(),
    home: { problem: home, place: null },
    level: "internal",
    content: {
      title,
      body: "",
      by_person: [],
      kind: {
        type: "symptom",
        run,
        time:
          minute === null
            ? null
            : {
                window: { start: start + minute * 60_000, end: start + (minute + 1) * 60_000 },
                source: "human",
              },
        measured: null,
        consequences: [],
      },
    },
  });
  const reply = await page.request.post(`/api/campaigns/${found.run.campaign}/board/changes`, {
    data: {
      batch: randomUUID(),
      ops: [
        { type: "add_problem", id: home, name: "By hand", place: null },
        added("Slow start", 1),
        added("A pause", 3),
        added("A late one", 18),
        added("No time yet", null),
      ],
    },
    headers: { Origin: new URL(page.url()).origin },
  });
  expect(reply.status(), await reply.text()).toBe(200);

  const above = page.getByRole("region", { name: strip.label.replace("{run}", "Run 1") });
  await expect(above).toHaveCount(0);
  await button(page, "Run 1").click();
  await expect(above).toBeVisible();
  const bars = above.getByRole("button", { name: /, \d\d:\d\d to \d\d:\d\d$/u });
  await expect(bars).toHaveCount(3);
  await expect(bars.first()).toHaveAccessibleName(/^Slow start/u);
  const { height } = await above.boundingBox();
  expect(height).toBeLessThanOrEqual(300);
  await expectAccessible(page);

  const panel = page.locator(".side-panel");
  const marked = above.locator("[data-marked]");
  await expect(marked).toHaveCount(0);
  await bars.nth(1).click();
  await expect(panel).toContainText("A pause");
  await expect(marked).toHaveCount(1);
  const place = await marked.getAttribute("style");
  await bars.first().press("Enter");
  await expect(panel).toContainText("Slow start");
  await expect(marked).not.toHaveAttribute("style", place);

  // The one that has no bar.
  await button(above, strip.more.one).click();
  await page.getByRole("menuitem", { name: /A late one$/u }).click();
  await expect(panel).toContainText("A late one");
  await page.getByRole("application", { name: keys }).press("Escape");

  await button(above, strip.close).click();
  await expect(bars).toHaveCount(0);
  await page.reload();
  await expect(button(above, strip.open)).toBeVisible();
  await expect(bars).toHaveCount(0);
  await button(above, strip.open).click();
  await expect(bars).toHaveCount(3);

  await button(page, allRuns).click();
  await expect(above).toHaveCount(0);
});

test("a run without results has one line above the board", async ({ page, email }) => {
  const run = await openRun(page, email);
  const { campaign } = (await (await page.request.get(`/api/runs/${run}`)).json()).run;
  await page.goto(`/campaigns/${campaign}/board?run=1`);
  await expect(page.getByText(text.results.says.notYet)).toBeVisible();
  await expect(button(page, strip.close)).toHaveCount(0);
});
