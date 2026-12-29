/* What a campaign still needs, and the list that goes to whoever has it. */
import { randomUUID } from "node:crypto";
import { readFileSync } from "node:fs";
import path from "node:path";

import { button, choose, expect, expectAccessible, openRun, test, text } from "./fixtures.mjs";

const { toFetch } = text.runs;
const scenario = path.join(process.env.E2E_SCENARIOS, "login-cascade");
const file = (name) => ({
  name,
  mimeType: "text/plain",
  buffer: readFileSync(path.join(scenario, name)),
});

// The page and the copied list say this timezone.
test.use({ timezoneId: "Europe/Zurich" });

test("the list to fetch says what, when and why, and is copied without private cards", async ({
  page,
  email,
}) => {
  const run = await openRun(page, email);
  await choose(page, file("script.jmx"), file("results.jtl"));
  await expect(page.getByText(text.results.put.sla)).toBeVisible({ timeout: 20_000 });
  const { campaign } = (await (await page.request.get(`/api/runs/${run}`)).json()).run;
  const home = randomUUID();
  const idea = (title, level, wanted) => ({
    type: "add_node",
    id: randomUUID(),
    home: { problem: home, place: null },
    level,
    content: {
      title,
      body: "",
      by_person: [],
      kind: {
        type: "hypothesis",
        runs: [run],
        status: { type: "open" },
        would_settle: wanted,
        left_out: null,
      },
    },
  });
  const changed = await page.request.post(`/api/campaigns/${campaign}/board/changes`, {
    data: {
      batch: randomUUID(),
      ops: [
        { type: "add_problem", id: home, name: "Slow login", place: null },
        idea("The pool is too small", "internal", "The curve of the connection pool"),
        idea("My own idea", "private", "The log of the proxy"),
      ],
    },
    headers: { Origin: new URL(page.url()).origin },
  });
  expect(changed.status(), await changed.text()).toBe(200);

  await page.goto(`/campaigns/${campaign}`);
  const list = page.getByRole("list", { name: toFetch.label });
  await expect(list).toContainText("The curve of the connection pool");
  await expect(list).toContainText("The log of the proxy");
  // The page was open before the run was worked out.
  await expect(list).toContainText(/\d\d:\d\d to /u, { timeout: 20_000 });
  await expectAccessible(page);

  await page.evaluate(() => {
    navigator.clipboard.writeText = async (copied) => {
      document.body.dataset.copied = copied;
    };
  });
  await button(page, toFetch.copyAll).click();
  const body = page.locator("body");
  await expect(body).toHaveAttribute(
    "data-copied",
    /1\. The curve of the connection pool\n +Test: .+\n +Time: .*\d{4}, \d\d:\d\d to .*\(Europe\/Zurich\)\n +Why: .*The pool is too small/u,
  );
  await expect(body).not.toHaveAttribute("data-copied", /proxy|My own idea/u);
});
