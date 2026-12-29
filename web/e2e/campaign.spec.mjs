/* The runs of a campaign beside each other, with made-up answers, and the first run by its files. */
import {
  button,
  expect,
  expectAccessible,
  fillFrom,
  heading,
  jtl,
  openRun,
  test,
  text,
} from "./fixtures.mjs";

const words = text.runs.table;
const START = Date.UTC(2026, 8, 9, 12);
const DAY = 86_400_000;
const MINUTE = 60_000;
const LIMIT = 2_000;
const NAMES = ["Login", "Search", "Add to cart", "Checkout", "Payment", "Refund", "Export"];
const RUNS = [
  { name: "Baseline", users: 200, p90: [400, 700, 400, 900, 800, 600, 1_100], errors: 0 },
  {
    name: "Average load",
    users: 800,
    p90: [600, 1_300, 600, 1_600, 1_400, 900, 11_400],
    errors: 1,
  },
  { name: "Stress", users: 1_200, p90: [800, 1_900, 900, 4_200, 3_100, 1_400, 1_600], errors: 8 },
  {
    name: "Peak",
    users: 1_500,
    p90: [2_600, 2_400, 1_300, 5_800, 4_400, 1_800, 1_900],
    errors: 29,
  },
  // Nobody tested the last action again.
  { name: "After the fix", users: 1_500, p90: [700, 1_500, 800, 1_200, 1_100, 1_200], errors: 1 },
];

function resultOf({ users, p90, errors }, index) {
  const start = START + index * DAY;
  const phase = {
    kind: "steady",
    window: { start, end: start + 30 * MINUTE },
    users,
  };
  const figures = p90.map((millis, place) => ({
    of: { element: `e${place}` },
    kind: "user_action",
    samples: 1_000,
    failures: errors,
    consequences: 0,
    total: 500_000,
    length: 30 * MINUTE,
    percentiles: { 90: millis },
  }));
  return {
    grouped_by: "script",
    source: "script",
    phases: [{ phase, figures: [] }],
    edges: "guessed",
    guess: [phase],
    left_out: [],
    figures,
    own_failures: 0,
    own_failures_decide: false,
    main: {
      of: { element: "e3" },
      kind: "user_action",
      points: Array.from({ length: 180 }, (_, point) => ({
        at: start + point * 10_000,
        users: Math.min(users, point * 50),
        p90: p90[3] * (p90[3] > LIMIT && point < 90 ? 0.4 : 1) + (point % 7) * 20,
      })),
    },
    judged: {
      verdicts: {
        verdicts: p90.map((millis, place) => ({
          element: `e${place}`,
          limit: { percentile: [90, LIMIT] },
          run: {
            samples: 1_000,
            measured: { type: "time", millis },
            outcome: millis > LIMIT ? "broken" : "kept",
          },
          phases: [null],
        })),
        without_samples: [],
        unknown: [],
      },
      detected: { incidents: [], notes: [] },
      against: null,
    },
    elements: p90.map((_, place) => ({
      id: `e${place}`,
      names: ["Buyers", NAMES[place]],
      is_transaction: true,
    })),
    scenarios: [],
    clues: [],
    recorded: null,
    time_split: [],
  };
}

/** Answers for runs that nobody made, in the campaign that `openRun` leaves behind. */
async function answerWith(page, answers) {
  await page.route("**/api/campaigns/*/runs", (route) =>
    route.fulfill({
      json: answers.map(({ name, files = { working: 0, read: 2, stopped: 0 } }, index) => ({
        run: {
          id: `0190a000-0000-7000-8000-00000000000${index}`,
          campaign: "made-up",
          number: index + 1,
          name,
          kind: null,
          created_at: new Date(START + index * DAY).toISOString(),
        },
        files,
      })),
    }),
  );
  await page.route(/\/api\/runs\/0190a000[^/]*$/u, (route) => {
    const { script = null } = answers[Number(route.request().url().at(-1))];
    return route.fulfill({ json: { run: {}, files: [], script } });
  });
  await page.route("**/api/runs/*/analysis", (route) => {
    const index = Number(new URL(route.request().url()).pathname.split("/").at(-2).at(-1));
    const { state = "read", result } = answers[index];
    return route.fulfill({ json: { state, result, edges: null } });
  });
}

const column = (page, name) => page.getByRole("columnheader").filter({ hasText: name });

test("five runs stand beside each other, and what broke a limit is marked", async ({
  page,
  email,
}) => {
  await page.setViewportSize({ width: 1440, height: 900 });
  await openRun(page, email);
  await fillFrom(page, {
    name: "limits.yaml",
    mimeType: "text/plain",
    buffer: Buffer.from("default:\n  avg_ms: 1000\n  p90_ms: 2000\n  error_rate: 0.01\n"),
  });
  await button(page, text.results.sla.save).click();
  await expect(button(page, text.results.sla.changeSla)).toBeVisible();
  await answerWith(
    page,
    RUNS.map((run, index) => ({ name: run.name, result: resultOf(run, index) })),
  );
  await page.getByRole("link", { name: "Checkout Q3", exact: true }).click();
  const table = page.getByRole("table", { name: words.label });
  await expect(column(page, "Peak")).toContainText("4 of 7 over a limit");
  await expect(column(page, "Peak")).toContainText("1,500 users");
  await expect(column(page, "Baseline")).toContainText(words.kept);
  await expect(column(page, "After the fix")).toContainText(words.kept);

  const checkout = table.getByRole("row", { name: /^Checkout/u }).getByRole("cell");
  await expect(checkout).toHaveText([
    "0.9 s",
    "1.6 s",
    `4.2 s${words.isOver}`,
    `5.8 s${words.isOver}`,
    "1.2 s",
  ]);
  const exported = table.getByRole("row", { name: /^Export/u }).getByRole("cell");
  await expect(exported.last()).toHaveText(words.none);
  const failed = table.getByRole("row", { name: words.failedRequests }).getByRole("cell");
  await expect(failed).toHaveText(["0%", "0.1%", "0.8%", "2.9%", "0.1%"]);
  // Everything is in sight at once.
  const box = await table.boundingBox();
  expect(box.y + box.height).toBeLessThanOrEqual(900);
  expect(box.x + box.width).toBeLessThanOrEqual(1440);
  await expectAccessible(page);

  await button(page, text.results.sla.changeSla).press("Enter");
  await button(page, text.results.sla.cancel).press("Enter");
  await expect(heading(page, text.results.sla.title)).toBeFocused();
});

test("a run without a verdict says why, and never that it kept its limits", async ({
  page,
  email,
}) => {
  await openRun(page, email);
  const kept = resultOf(RUNS[0], 0);
  await answerWith(page, [
    { name: "Without limits", result: { ...kept, judged: null } },
    { name: "Still read", state: "reading", result: null },
    { name: "Only a script", state: null, result: null },
    {
      name: "Two scripts",
      state: "waiting",
      result: null,
      script: { state: "refused", refusal: { code: "choose_main", scripts: ["a.jmx", "b.jmx"] } },
    },
    { name: "Broken", state: "failed", result: null, files: { working: 0, read: 1, stopped: 1 } },
    { name: "Planned", files: { working: 0, read: 0, stopped: 0 } },
  ]);
  await page.getByRole("link", { name: "Checkout Q3", exact: true }).click();
  await expect(column(page, "Without limits")).toContainText(words.noLimits);
  // Without numbers they aren't empty columns, but stand in the list below.
  await expect(page.getByRole("columnheader")).toHaveCount(2);
  const others = page.getByRole("list", { name: text.runs.others });
  const row = (name) => others.getByRole("listitem").filter({ hasText: name });
  await expect(row("Still read")).toContainText(words.working);
  await expect(row("Only a script")).toContainText(words.noResults);
  await expect(row("Two scripts")).toContainText(words.whichScript);
  await expect(row("Broken")).toContainText(words.failed);
  await expect(row("Broken")).toContainText(text.runs.filesStopped.one);
  await expect(others.getByRole("link", { name: "Planned" })).toBeVisible();
  await expect(page.getByText(words.kept)).toHaveCount(0);
  await expectAccessible(page);
});

test("files dropped on an empty campaign make its first run and open it", async ({
  page,
  email,
}) => {
  await openRun(page, email);
  const [{ id }] = await (await page.request.get("/api/projects")).json();
  const made = await page.request.post(`/api/projects/${id}/campaigns`, {
    data: { name: "Checkout Q4" },
    headers: { Origin: new URL(page.url()).origin },
  });
  const campaign = (await made.json()).id;
  await page.goto(`/campaigns/${campaign}`);
  await expect(heading(page, text.files.drop)).toBeVisible();
  await expectAccessible(page);

  const { name, mimeType, buffer } = jtl("first.jtl", [`${START},120,Login,Shop 1-1,true`]);
  const dropped = await page.evaluateHandle(
    ([called, type, content]) => {
      const data = new DataTransfer();
      data.items.add(new File([content], called, { type }));
      return data;
    },
    [name, mimeType, buffer.toString()],
  );
  const place = heading(page, text.files.drop);
  await place.dispatchEvent("dragover", { dataTransfer: dropped });
  await place.dispatchEvent("drop", { dataTransfer: dropped });
  await expect(heading(page, "Run 1")).toBeVisible();
  await expect(page.getByText("first.jtl", { exact: true }).first()).toBeVisible();
  const runs = await (await page.request.get(`/api/campaigns/${campaign}/runs`)).json();
  expect(runs).toHaveLength(1);
  await expect(button(page, text.files.choose)).toHaveCount(0);
});
