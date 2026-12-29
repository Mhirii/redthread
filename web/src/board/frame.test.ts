import { expect, test } from "vitest";

import { CARD_WIDTH, ZOOM_TO_READ, ZOOM_TO_READ_LEAST } from "../theme/sizes";
import { frameTied, sees } from "./camera";

/** What is left of 1440 by 900 beside the opened card. */
const screen = { width: 880, height: 846 };
const card = (x: number, y: number) => ({ x, y, width: CARD_WIDTH, height: 160 });
const own = card(400, 400);

test("a card is shown with the ones it is tied to", () => {
  const tied = [card(0, 300), card(800, 600)];
  const view = frameTied(own, tied, screen, null);
  for (const box of [own, ...tied]) expect(sees(view, box, screen)).toBe(true);
  expect(view.zoom).toBeGreaterThanOrEqual(ZOOM_TO_READ_LEAST);
});

test("one that is too far away is left out, and the near one stays", () => {
  const [near, far] = [card(0, 400), card(9000, 400)];
  const view = frameTied(own, [far, near], screen, null);
  expect(sees(view, own, screen)).toBe(true);
  expect(sees(view, near, screen)).toBe(true);
  expect(sees(view, far, screen)).toBe(false);
});

test("nothing moves when they can be seen already, and a card alone is read as always", () => {
  const first = frameTied(own, [card(0, 400)], screen, null);
  expect(frameTied(own, [card(0, 400)], screen, first)).toBe(first);
  expect(frameTied(own, [], screen, null).zoom).toBe(ZOOM_TO_READ);
});
