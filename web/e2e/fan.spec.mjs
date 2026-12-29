/* A stack with more in it than a fan has cards for. */
import { randomUUID } from "node:crypto";

import { expect, expectAccessible, openRun, test, text } from "./fixtures.mjs";

const { panel, fan: words, keys, find } = text.board;
const TITLE = "Login fails";
const fill = (line, count) => line.replace("{count}", String(count));

/** The user action goes first, and its requests follow. */
const action = (name, requests) => {
  const id = randomUUID();
  const inside = Array.from({ length: requests }, (_, index) => ({
    id: randomUUID(),
    names: ["Users", name, `${name}, request ${index + 1}`],
    is_transaction: false,
  }));
  return [{ id, names: ["Users", name], is_transaction: true }, ...inside];
};

/** Each request of an order failed 100 times, of a search 50 times, and of browsing 20
 *  times. The action failed as often as all of them. */
function failures(index) {
  if (index === 0) return 1_400;
  if (index < 15) return 100;
  if (index === 15) return 450;
  if (index < 25) return 50;
  if (index === 25) return 160;
  return index < 34 ? 20 : 1;
}

/** Only an analysis may say what failed after a card, so the page reads it on the way from the server. */
function failAfter(consequences) {
  const filled = (_, value) => (value?.type === "symptom" ? { ...value, consequences } : value);
  window.EventSource = class extends EventSource {
    addEventListener(name, hear, ...options) {
      const heard = ({ data }) => {
        hear(new MessageEvent(name, { data: JSON.stringify(JSON.parse(data), filled) }));
      };
      super.addEventListener(name, name === "board" ? heard : hear, ...options);
    }
  };
}

test.use({ viewport: { width: 1440, height: 900 }, contextOptions: { reducedMotion: "reduce" } });

test("a stack of 200 has ten cards, and the last one opens the table with all of them", async ({
  page,
  email,
}) => {
  const run = await openRun(page, email);
  const order = action("Submit order", 14);
  const search = action("Search", 9);
  const browse = action("Browse", 8);
  const others = Array.from({ length: 166 }, (_, index) => action(`Step ${index + 1}`, 0)[0]);
  const elements = [...order, ...search, ...browse, ...others];
  expect(elements).toHaveLength(200);
  const { campaign } = (await (await page.request.get(`/api/runs/${run}`)).json()).run;
  const home = randomUUID();
  const card = {
    type: "add_node",
    id: randomUUID(),
    home: { problem: home, place: null },
    level: "internal",
    content: {
      title: TITLE,
      body: "",
      by_person: [],
      kind: {
        type: "symptom",
        run,
        time: null,
        measured: null,
        consequences: [],
      },
    },
  };
  const reply = await page.request.post(`/api/campaigns/${campaign}/board/changes`, {
    data: {
      batch: randomUUID(),
      ops: [{ type: "add_problem", id: home, name: "Login", place: null }, card],
    },
    headers: { Origin: new URL(page.url()).origin },
  });
  expect(reply.status(), await reply.text()).toBe(200);
  const consequences = elements.map(({ id, names }, index) => ({
    element: id,
    name: names.at(-1),
    failed_samples: failures(index),
    via: [],
  }));
  await page.addInitScript(failAfter, consequences);

  const board = page.getByRole("application", { name: keys });
  const cards = page.locator(".fan").getByRole("button");
  const failed = page.locator(".side-panel").getByRole("table", { name: panel.failed });
  const heading = page.locator(".side-panel").getByRole("heading", { name: panel.failed });
  const open = async () => {
    await page.goto(`/campaigns/${campaign}/board`);
    const shown = page.locator(".react-flow .card");
    await expect(shown).toContainText(TITLE);
    const field = page.getByRole("searchbox", { name: find });
    await field.fill(TITLE);
    await field.press("Enter");
    await expect(shown).toHaveAttribute("data-current", "true");
    await board.press("Escape");
  };

  // The run has no result, so nobody knows which request belongs to which user action.
  await open();
  await board.press("f");
  await expect(cards).toHaveCount(10);
  await expect(cards.first()).toContainText("Submit order");
  await expect(cards.last()).toContainText(fill(words.more, 191));
  await expectAccessible(page);
  for (const press of [
    async () => cards.last().click(),
    async () => {
      await cards.last().focus();
      await page.keyboard.press("Enter");
    },
  ]) {
    // oxlint-disable-next-line no-await-in-loop -- first by mouse, then by key
    await press();
    // oxlint-disable-next-line no-await-in-loop -- first by mouse, then by key
    await expect(failed.getByRole("rowheader")).toHaveCount(200);
    // oxlint-disable-next-line no-await-in-loop -- first by mouse, then by key
    await expect(heading).toBeFocused();
    // oxlint-disable-next-line no-await-in-loop -- first by mouse, then by key
    await expect(heading).toBeInViewport();
    // oxlint-disable-next-line no-await-in-loop -- first by mouse, then by key
    await page.keyboard.press("Escape");
    // oxlint-disable-next-line no-await-in-loop -- first by mouse, then by key
    await expect(page.locator(".side-panel")).toHaveCount(0);
    // oxlint-disable-next-line no-await-in-loop -- first by mouse, then by key
    await board.press("f");
    // oxlint-disable-next-line no-await-in-loop -- first by mouse, then by key
    await expect(cards).toHaveCount(10);
  }

  // With a result, the requests of one user action are one card.
  await page.route(`**/api/runs/${run}/analysis`, async (route) => {
    const answer = await route.fetch();
    await route.fulfill({ json: { ...(await answer.json()), result: { elements, phases: [] } } });
  });
  await page.goto(`/campaigns/${campaign}/board`);
  const stack = page.locator(".react-flow .card .stack");
  await expect(async () => {
    // It loads when the mouse reaches the card, and a fan that is open already stays as it is.
    await page.mouse.move(5, 400);
    await expect(cards).toHaveCount(0, { timeout: 2_000 });
    await stack.hover();
    await expect(cards.nth(0)).toContainText(fill(words.requests, 14), { timeout: 2_000 });
  }).toPass();
  await expect(cards).toHaveCount(10);
  await expect(cards.nth(0)).toContainText(fill(words.failure, "1,400"));
  await expect(cards.nth(1)).toContainText(fill(words.requests, 9));
  await expect(cards.nth(1)).toContainText(fill(words.failure, 450));
  // 15, 10 and 9 rows are in the three groups, and six more have a card.
  await expect(cards.last()).toContainText(fill(words.more, 160));
  // The next card lies over its middle.
  await cards.nth(2).dispatchEvent("click", { detail: 1 });
  const row = failed.getByRole("row").filter({ hasText: "Browse" }).first();
  await expect(row).toBeFocused();
  await expect(row).toBeInViewport();
  await expectAccessible(page);
});
