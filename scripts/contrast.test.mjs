// Every pair of colours the design puts on top of each other can be read. The pairs come with the
// design, the values from the file the app uses.
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import path from "node:path";
import { test } from "node:test";

const root = path.resolve(import.meta.dirname, "..");
const css = readFileSync(path.join(root, "web/src/theme/theme.css"), "utf8");
const pairs = JSON.parse(readFileSync(path.join(root, "design/contrast.json"), "utf8"));
/** The colours of each theme by themselves, because all of them use the same names. */
const themes = new Map(
  [...css.matchAll(/\[data-theme="(\w+)"\] \{([^}]*)\}/g)].map(([, theme, block]) => [
    theme,
    new Map(
      [...block.matchAll(/--([\w-]+):\s*(#[0-9a-f]{6});/g)].map(([, name, value]) => [name, value]),
    ),
  ]),
);

/** WCAG's relative luminance. */
function luminance(theme, name) {
  const hex = themes.get(theme).get(name);
  assert.ok(hex, `${name} is not an opaque colour of ${theme} in theme.css`);
  const [r, g, b] = [1, 3, 5].map((start) => {
    const channel = Number.parseInt(hex.slice(start, start + 2), 16) / 255;
    return channel <= 0.040_45 ? channel / 12.92 : ((channel + 0.055) / 1.055) ** 2.4;
  });
  return 0.2126 * r + 0.7152 * g + 0.0722 * b;
}

function contrast(theme, one, other) {
  const [dark, light] = [luminance(theme, one), luminance(theme, other)].toSorted((a, b) => a - b);
  return (light + 0.05) / (dark + 0.05);
}

for (const theme of ["casebook", "clean", "detective"]) {
  test(`every pair of colours can be read in ${theme}`, () => {
    assert.ok(pairs.length > 100);
    for (const { color, on, min } of pairs) {
      const is = contrast(theme, color, on);
      assert.ok(is >= min, `${theme}: ${color} on ${on} is ${is.toFixed(2)}, and needs ${min}`);
    }
  });
}
