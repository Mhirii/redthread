/* What the client sees of the demo's report, and how an export of it will look. */
import { button, expect, expectAccessible, heading, logIn, test, text } from "./fixtures.mjs";
import { fill } from "../src/text/en.ts";
import { counted } from "../src/text/when.ts";

const words = text.report;
const { client, export: out } = words;
const { publish, saved, level } = text.board.panel;
const INDEX = "A missing index slows down checkout";
const TOKENS = "Login stops when the token service runs out of memory";
const UNCHECKED = "Wait 10 s and never resend a checkout";

const box = (page, name) => page.getByRole("checkbox", { name });
const hidden = (page, name) => page.getByText(fill(client.hidden, { name }), { exact: true });
const dialog = (page) => page.getByRole("alertdialog");
const slides = (page) => page.getByRole("list", { name: out.slides }).getByRole("button");
const open = (page, name) => page.getByRole("link", { name, exact: true });

test.use({ viewport: { width: 1440, height: 900 }, contextOptions: { reducedMotion: "reduce" } });

test.beforeEach(async ({ page, email }) => {
  await logIn(page, email);
  await page.goto("/demo/checkout/report");
  await button(page, words.empty.write).press("Enter");
  await expect(heading(page, "Checkout Q3 performance tests")).toBeVisible();
  await button(page, level.client).press("Enter");
  await expect(page).toHaveURL(/version=client$/u);
});

test("nothing is in the client version until it is ticked", async ({ page }) => {
  await expect(page.getByText(client.noFindings)).toBeVisible();
  await expect(page.getByRole("checkbox")).toHaveCount(8);
  await expect(page.getByRole("checkbox", { checked: true })).toHaveCount(0);
  await expect(box(page, UNCHECKED)).toBeDisabled();
  await expect(hidden(page, INDEX)).toBeVisible();
  await expectAccessible(page);

  const all = button(page, counted(client.showReady, 7));
  await all.press("Enter");
  await expect(dialog(page)).toContainText(fill(client.showAll, { count: 7 }));
  await expect(dialog(page)).not.toContainText(UNCHECKED);
  await expectAccessible(page);
  await dialog(page).getByRole("button", { name: publish.keep }).press("Enter");
  await expect(all).toBeFocused();
  await expect(page.getByRole("checkbox", { checked: true })).toHaveCount(0);

  await all.press("Enter");
  await dialog(page).getByRole("button", { name: publish.confirm }).press("Enter");
  await expect(page.getByRole("checkbox", { checked: true })).toHaveCount(7);
  await expect(page.getByText(fill(client.shown, { count: 7 }), { exact: true })).toBeVisible();
  await expect(page.getByRole("button", { name: text.board.undo })).toHaveCount(0);
  await expect(heading(page, `1. ${INDEX}`)).toBeVisible();
  await expect(hidden(page, INDEX)).toHaveCount(0);
  // In the finding that it is for, and among the recommendations.
  await expect(hidden(page, UNCHECKED).first()).toBeVisible();
  await expectAccessible(page);
});

test("one finding is shown and hidden again", async ({ page }) => {
  await box(page, TOKENS).press("Space");
  await expect(dialog(page)).toContainText(publish.title);
  await dialog(page).getByRole("button", { name: publish.confirm }).press("Enter");
  await expect(heading(page, `1. ${TOKENS}`)).toBeVisible();
  await expect(box(page, TOKENS)).toBeFocused();
  await box(page, TOKENS).press("Space");
  await expect(page.getByText(client.noFindings)).toBeVisible();
  await expect(page.getByText(saved.wasPublic, { exact: true })).toBeVisible();
});

test("what to look at before sending is said here and in the export", async ({ page }) => {
  await expect(page.getByText("14:50 to 15:02 as left out, and nothing explains it")).toBeVisible();
  await open(page, out.open).press("Enter");
  await expect(page.getByText(out.numbersOnly)).toBeVisible();
  await button(page, out.choose).press("Enter");
  await box(page, INDEX).press("Space");
  await dialog(page).getByRole("button", { name: publish.confirm }).press("Enter");
  await expect(heading(page, `1. ${INDEX}`)).toBeVisible();
  await open(page, out.open).press("Enter");
  await expect(page.getByText(counted(out.doubts, 1))).toBeVisible();
  await button(page, out.look).press("Enter");
  await button(page, client.doubts.nameGap).press("Enter");
  await expect(page.getByText(client.doubts.gapNamed)).toBeVisible();
  await button(page, client.doubts.unnameGap).press("Enter");
  await button(page, client.doubts.nameGap).press("Enter");
  await expect(page.getByText(client.doubts.gapNamed)).toBeVisible();
  // Esc leaves the text, and once more goes to the list beside it.
  const field = page.getByRole("textbox", { name: words.paragraph }).first();
  await field.focus();
  await page.keyboard.press("Escape");
  await page.keyboard.press("Escape");
  await expect(heading(page, client.title)).toBeFocused();
  await open(page, out.open).press("Enter");
  await expect(slides(page).first()).toBeVisible();
  await expect(button(page, out.look)).toHaveCount(0);
});

test("the export shows every slide, large ones by the arrow keys, and the text", async ({
  page,
}) => {
  await open(page, out.open).press("Enter");
  await expect(slides(page).first()).toBeVisible();
  const all = await slides(page).count();
  const download = button(page, counted(out.download, all));
  await expect(download).toBeDisabled();
  await expect(download).toHaveAccessibleDescription(out.notYet);
  await expectAccessible(page);

  await button(page, out.few).press("Enter");
  await expect(page).toHaveURL(/length=few/u);
  expect(await slides(page).count()).toBeLessThan(all);
  await slides(page).nth(7).press("Enter");
  const large = page.getByRole("dialog");
  await expect(large).toHaveAccessibleName(`8. ${out.names.overview}`);
  await expectAccessible(page);
  await page.keyboard.press("ArrowRight");
  await expect(large).toHaveAccessibleName(`9. ${fill(out.names.chart, { name: "Stress" })}`);
  await page.keyboard.press("Escape");
  await expect(slides(page).nth(7)).toBeFocused();

  // The client's slides name no finding, and those of the team do.
  const deck = page.getByRole("main");
  await expect(deck).not.toContainText(INDEX);
  await button(page, out.us).press("Enter");
  await expect(deck).toContainText(INDEX);
  await button(page, out.formats.markdown).press("Enter");
  await expect(page.getByRole("region", { name: out.preview })).toContainText(`### 1. ${INDEX}`);
  await expectAccessible(page);
});
