/* What evidence shows on the real board. It is added as when a suggestion is accepted, because
   suggesting has a test of its own. */
// oxlint-disable no-await-in-loop -- one thing after another, as a person does it
import { randomUUID } from "node:crypto";

import { choose, expect, expectAccessible, openRun, test, text } from "./fixtures.mjs";

const words = text.board;
const { errors } = text;
const START = Date.UTC(2026, 2, 3, 12);
/** Reading and analyzing one small file. */
const WORKED_OUT = { timeout: 60_000 };
/** A query has 30 s. */
const STOPPED = { timeout: 45_000 };

test.use({ viewport: { width: 1440, height: 900 }, contextOptions: { reducedMotion: "reduce" } });

const HEADER = "timeStamp,elapsed,label,responseCode,responseMessage,threadName,success";
/** One request each second for a minute, of which the last but one fails. */
const lines = Array.from({ length: 60 }, (_, second) => {
  const [label, elapsed] = second % 3 === 2 ? ["Login", 100] : ["Pay", 200];
  const end = second === 58 ? "500,Pool exhausted,User 1,false" : "200,OK,User 1,true";
  return `${START + second * 1000},${elapsed},${label},${end}`;
});
const results = {
  name: "results.jtl",
  mimeType: "text/plain",
  buffer: Buffer.from(`${HEADER}\n${lines.join("\n")}\n`),
};

const query = (sql) => ({ type: "query", sql });

const evidence = (run, to, title, kind, source) => {
  const id = randomUUID();
  const by = { type: "person" };
  const window = { start: START, end: START + 60_000 };
  return [
    {
      type: "add_node",
      id,
      home: null,
      level: null,
      content: {
        title,
        body: "",
        by_person: [],
        kind: {
          type: "evidence",
          run,
          time: { window, source: "data" },
          content: { type: "drawing", kind, source },
          strokes: [],
          body_by: by,
        },
      },
    },
    {
      type: "add_link",
      id: randomUUID(),
      from: id,
      to,
      level: "internal",
      content: { kind: "supports", rationale: "", rationale_by: by, side_by: by },
    },
  ];
};

test("evidence shows what it points at, or why it can't", async ({ page, email }) => {
  test.slow();
  const run = await openRun(page, email);
  await choose(page, results);
  const get = async (url) => (await page.request.get(url)).json();
  await expect
    .poll(async () => (await get(`/api/runs/${run}/analysis`)).result !== null, WORKED_OUT)
    .toBe(true);
  const found = await get(`/api/runs/${run}`);
  const { campaign } = found.run;
  const [file] = found.files;

  const [home, card] = [randomUUID(), randomUUID()];
  const slow = Array.from("abcdefg", (name) => `rows ${name}`).join(", ");
  const sum = Array.from("abcdefg", (name) => `${name}.elapsed`).join(" + ");
  const shown = [
    [
      "Response time",
      "curve",
      query(
        "SELECT date_bin(INTERVAL '10 seconds', start) AS at, max(elapsed) AS value, 'ms' AS unit FROM rows GROUP BY 1",
      ),
    ],
    [
      "Requests",
      "bars",
      query("SELECT label AS name, count(*) AS value FROM rows GROUP BY label ORDER BY label"),
    ],
    [
      "Over time",
      "heat",
      query(
        "SELECT label AS name, date_bin(INTERVAL '30 seconds', start) AS across, count(*) AS value FROM rows GROUP BY 1, 2 ORDER BY 1",
      ),
    ],
    [
      "Failures",
      "values",
      query("SELECT 'Failed' AS name, count(*) AS value, true AS red FROM rows WHERE NOT success"),
    ],
    [
      "What it said",
      "log",
      {
        type: "file",
        file: file.id,
        lines: [{ first: 59, last: 60 }],
        columns: [],
        window: null,
        highlight: [{ first: 60, last: 60 }],
      },
    ],
    ["Wrong", "bars", query("SELECT nothing FROM rows")],
    [
      "Slow",
      "bars",
      query(`SELECT 'All' AS name, count(*) AS value FROM ${slow} WHERE ${sum} < 0`),
    ],
  ];
  const hypothesis = {
    title: "The pool is too small",
    body: "Every request waits for one.",
    by_person: [],
    kind: {
      type: "hypothesis",
      runs: [run],
      status: { type: "open" },
      would_settle: "",
      left_out: null,
    },
  };
  const reply = await page.request.post(`/api/campaigns/${campaign}/board/changes`, {
    data: {
      batch: randomUUID(),
      ops: [
        { type: "add_problem", id: home, name: "Slow checkout", place: null },
        {
          type: "add_node",
          id: card,
          home: { problem: home, place: null },
          level: "internal",
          content: hypothesis,
        },
        ...shown.flatMap(([title, kind, source]) => evidence(run, card, title, kind, source)),
      ],
    },
    headers: { Origin: new URL(page.url()).origin },
  });
  expect(reply.status(), await reply.text()).toBe(200);

  await page.goto(`/campaigns/${campaign}/board`);
  const search = page.getByRole("searchbox", { name: words.find });
  await search.fill(hypothesis.title);
  await search.press("Enter");
  await page.getByRole("application", { name: words.keys }).press("Escape");
  await page.keyboard.press("Enter");
  const panel = page.locator(".side-panel");
  const open = (title) => panel.locator("button[data-file]").filter({ hasText: title }).click();
  const drawing = (title) => panel.getByRole("img", { name: new RegExp(`^${title}\\.`, "u") });

  // Two are read at once, and the slow one keeps one of the two places for 30 s.
  for (const [title, says] of [
    ["Response time", "The highest is 200 ms and the last 200 ms."],
    ["Requests", "Login 20, Pay 40."],
    ["Over time", "The most in Pay"],
    ["Failures", "Failed 1."],
    ["What it said", "Pay 500 Pool exhausted"],
  ]) {
    await open(title);
    await expect(drawing(title)).toHaveAccessibleName(new RegExp(says, "u"), WORKED_OUT);
  }
  await open("Wrong");
  await expect(panel.getByText(errors.query_refused)).toBeVisible();
  await expectAccessible(page);
  await open("Slow");
  await expect(panel.getByText(errors.query_too_slow)).toBeVisible(STOPPED);
  await open("Requests");
  await expect(drawing("Requests")).toBeVisible();
});
