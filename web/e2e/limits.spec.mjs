/* The limits of a campaign: typed, read from a file, and taken over by the next campaign. */
import { button, expect, expectAccessible, heading, openRun, test, text } from "./fixtures.mjs";
import { fill } from "../src/text/en.ts";

const words = text.results.sla;
const all = (page) => page.getByRole("group", { name: words.all, exact: true });
const yaml = (lines) => ({
  name: "limits.yaml",
  mimeType: "text/plain",
  buffer: Buffer.from(`${lines.join("\n")}\n`),
});

/** Picks a file as someone would, because the files of the run are chosen on the same page. */
async function fillFrom(page, file) {
  const picker = page.waitForEvent("filechooser");
  await button(page, words.file).click();
  await (await picker).setFiles([file]);
}

test("limits come from a file, and count for the next campaign after one click", async ({
  page,
  email,
}) => {
  await openRun(page, email);
  await expect(page.getByText(words.ask)).toBeVisible();
  await button(page, words.save).click();
  await expect(page.getByText(words.wrong.none)).toBeVisible();

  const average = all(page).getByLabel(words.fields.average);
  await average.fill("700");
  await fillFrom(page, yaml(["default:", "  avg_ms: 5", "  max_ms: 9"]));
  const refused = fill(words.refused.unknown_limit, { line: "3", name: "max_ms" });
  await expect(page.getByText(refused)).toBeVisible();
  await expect(average).toHaveValue("700");
  await expectAccessible(page);

  await fillFrom(
    page,
    yaml([
      "default:",
      "  avg_ms: 1000",
      "  p90_ms: 2000",
      "  error_rate: 0.01",
      "overrides:",
      '  "Checkout":',
      "    p90_ms: 3000",
      "    p95_ms: 4000",
    ]),
  );
  await expect(average).toHaveValue("1000");
  await expect(all(page).getByLabel(words.fields.failed)).toHaveValue("1");
  const checkout = page.getByRole("group", { name: "Checkout", exact: true });
  await expect(checkout.getByLabel(words.fields.others)).toHaveValue("p95: 4000");
  await expectAccessible(page);
  await button(page, words.save).click();
  await expect(heading(page, words.title)).toBeFocused();
  const everyAction = "All actions: average 1 s, p90 2 s, errors 1%.";
  await expect(page.getByText(everyAction)).toBeVisible();
  await expect(page.getByText("Checkout: p90 3 s, p95 4 s.")).toBeVisible();

  // The same on the page of the campaign, and as a proposal in the next one.
  await page.getByRole("link", { name: "Checkout Q3", exact: true }).click();
  await expect(page.getByText(everyAction)).toBeVisible();
  await page.getByRole("link", { name: "Webshop", exact: true }).click();
  await page.getByLabel(text.campaigns.name, { exact: true }).fill("Checkout Q4");
  await page.keyboard.press("Enter");
  await expect(heading(page, "Checkout Q4")).toBeVisible();
  await expect(page.getByText(fill(words.confirm, { name: "Checkout Q3" }))).toBeVisible();
  await expect(page.getByText(everyAction)).toBeHidden();
  await expectAccessible(page);
  await button(page, words.save).click();
  await expect(page.getByText(everyAction)).toBeVisible();
  await page.reload();
  await expect(page.getByText(everyAction)).toBeVisible();
});

test("one action gets limits of its own with the keyboard alone", async ({ page, email }) => {
  await openRun(page, email);
  await button(page, words.addAction).focus();
  await page.keyboard.press("Enter");
  const name = page.getByLabel(words.action, { exact: true });
  await expect(name).toBeFocused();
  await page.keyboard.type("Pay");
  await page.keyboard.press("Tab");
  await page.keyboard.type("1,500");
  await expectAccessible(page);
  await page.keyboard.press("Enter");
  await expect(page.getByText("Pay: average 1.5 s.")).toBeVisible();

  await button(page, words.changeSla).click();
  await button(page, words.remove).focus();
  await page.keyboard.press("Enter");
  await expect(button(page, words.addAction)).toBeFocused();
  await expect(name).toBeHidden();
});
