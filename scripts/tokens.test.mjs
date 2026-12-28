import assert from "node:assert/strict";
import { test } from "node:test";

import { untokened } from "../web/scripts/tokens.mjs";

const refused = (line) => untokened(line).length > 0;

test("a look that isn't a token is refused", () => {
  for (const look of [
    `className="bg-[#fff]"`,
    `style={{ color: "#1a2b3c" }}`,
    `fill="#abc"`,
    `style={{ color: "rgb(0 0 0)" }}`,
    `className="w-[37px]"`,
    `className="hover:p-[3px] flex"`,
    `className="text-[13px]/[18px]"`,
    `className="[margin:3px]"`,
    `className="bg-red-500"`,
    `className="border-white"`,
    `className="hover:text-slate-50"`,
    `className="transition-opacity duration-300"`,
    `className="delay-75"`,
    `className="flex transition hover:p-2"`,
    `className="animate-spin"`,
    `className="bg-taupe-500"`,
    `style={{ width: "37px" }}`,
    `style={{ margin: "1.5rem" }}`,
    `style={{ color: "white" }}`,
    `fill="red"`,
    // A line of a longer template string has no quotes of its own.
    `  bg-[#fff] w-[37px]`,
    `  text-red-500`,
    `  padding: 13px;`,
    `className="opacity-0 transition-opacity"`,
  ]) {
    assert.ok(refused(look), look);
  }
});

test("a stylesheet outside the theme can't hold a colour either", () => {
  assert.deepEqual(untokened("  color: #fff;"), ["1: a hex colour, #fff"]);
});

test("tokens, conditions and ordinary code are fine", () => {
  for (const line of [
    `className="bg-surface-panel text-ink-muted rounded-m h-(--control-m)"`,
    `className="data-[side=top]:pt-2 [&>svg]:shrink-0"`,
    `className="transition-opacity delay-(--speed-wait) duration-(--speed-fast)"`,
    `const first = rows[0]; const name = "x";`,
    `const pattern = names["first"];`,
    `href="#results"`,
    `text: "Order #1234567 has [brackets] in it"`,
  ]) {
    assert.deepEqual(untokened(line), [], line);
  }
});
