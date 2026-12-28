// Every pair of colours the design puts on top of each other can be read. The pairs come with the
// design, the values from the file the app uses.
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import path from "node:path";
import { test } from "node:test";

const root = path.resolve(import.meta.dirname, "..");
const css = readFileSync(path.join(root, "web/src/theme/theme.css"), "utf8");
const pairs = JSON.parse(readFileSync(path.join(root, "design/contrast.json"), "utf8"));
const values = new Map(
  [...css.matchAll(/--([\w-]+):\s*(#[0-9a-f]{6});/g)].map(([, name, value]) => [name, value]),
);

/** WCAG's relative luminance. */
function luminance(name) {
  assert.ok(values.has(name), `${name} is not an opaque colour in theme.css`);
  const hex = values.get(name);
  const [r, g, b] = [1, 3, 5].map((start) => {
    const channel = Number.parseInt(hex.slice(start, start + 2), 16) / 255;
    return channel <= 0.040_45 ? channel / 12.92 : ((channel + 0.055) / 1.055) ** 2.4;
  });
  return 0.2126 * r + 0.7152 * g + 0.0722 * b;
}

function contrast(one, other) {
  const [dark, light] = [luminance(one), luminance(other)].toSorted((a, b) => a - b);
  return (light + 0.05) / (dark + 0.05);
}

test("every pair of colours can be read", () => {
  assert.ok(pairs.length > 100);
  for (const { color, on, min } of pairs) {
    const is = contrast(color, on);
    assert.ok(is >= min, `${color} on ${on} is ${is.toFixed(2)}, and needs ${min}`);
  }
});
