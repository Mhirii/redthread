/* A run whose files are read, on the demo: its phases, its SLA, and putting it on the board. */
import { button, expect, expectAccessible, heading, logIn, test, text } from "./fixtures.mjs";
import { fill } from "../src/text/en.ts";

const words = text.results;
const { phases, sla, put, stats } = words;
/** The title of the table, whichever user action it is about. */
const PHASES = new RegExp(`^${fill(phases.title, { action: "" })}`, "u");
const { ramp_up: rampUp, steady, ramp_down: rampDown } = phases.kinds;

const edge = (page, before, after) =>
  page.getByRole("slider", { name: fill(phases.edge, { before, after }), exact: true });
const chart = (page) => page.getByRole("slider", { name: /^Users and Checkout p90/u });
const row = (page, name) =>
  page.getByRole("table", { name: PHASES }).getByRole("row").filter({ hasText: name });
const over = (page) =>
  page.getByRole("region", { name: words.numbers }).getByRole("definition").last();
const about = (action, name) => fill(text.files.aboutFile, { action, name });

test("the board leads to a new run, and the run leads back", async ({ page, email }) => {
  await logIn(page, email);
  await page.goto("/demo/checkout");
  await page.getByRole("link", { name: text.board.newRun, exact: true }).click();
  await expect(heading(page, "Stress 2")).toBeVisible();
  await page.getByRole("link", { name: words.back, exact: true }).click();
  await expect(page).toHaveURL(/\/demo\/checkout$/u);
});

async function openReady(page, email, search = "") {
  await logIn(page, email);
  await page.goto(`/demo/checkout/new-run${search}`);
  await expect(heading(page, search ? "Stress" : "Stress 2")).toBeVisible();
}

test("a read run shows its numbers, and has no accessibility problems", async ({ page, email }) => {
  await openReady(page, email);
  await expect(over(page)).toHaveText(fill(stats.overOf, { over: "2", all: "7" }));
  await expect(row(page, steady)).toContainText("7:12");
  await expect(heading(page, fill(words.different.title, { run: "Stress" }))).toBeVisible();
  await expectAccessible(page);
});

test("the phases are moved by keyboard, and the results follow", async ({ page, email }) => {
  await openReady(page, email);
  const first = edge(page, rampUp, steady);
  const before = await row(page, rampUp).textContent();
  // By Tab, because Safari's skips some fields.
  await chart(page).focus();
  await page.keyboard.press("Tab");
  await expect(first).toBeFocused();
  await page.keyboard.press("ArrowRight");
  await expect(first).toHaveAttribute("aria-valuetext", "14:07:24");
  await expect(row(page, steady)).toContainText("7:24");
  await page.keyboard.press("PageUp");
  await expect(row(page, steady)).toContainText("9:24");
  await expect(row(page, rampUp)).not.toHaveText(before);
  // The two edges never cross.
  await page.keyboard.press("End");
  await expect(row(page, steady)).toContainText("54:00");
  await expect(row(page, rampDown)).toContainText("56:00");
  await button(page, phases.back).click();
  await expect(row(page, rampUp)).toHaveText(before);
  await expect(page.getByText(phases.guessed, { exact: true })).toBeVisible();
  await expect(heading(page, PHASES)).toBeFocused();
});

test("an edge is dragged with the mouse", async ({ page, email }) => {
  await openReady(page, email);
  const last = edge(page, steady, rampDown);
  await last.scrollIntoViewIfNeeded();
  const box = await last.locator("..").boundingBox();
  const [x, y] = [box.x + box.width / 2, box.y + 30];
  await page.mouse.move(x, y);
  await page.mouse.down();
  await page.mouse.move(x - 120, y, { steps: 6 });
  await page.mouse.up();
  await expect(row(page, rampDown)).not.toContainText("56:00");
  await expect(page.getByText(phases.moved, { exact: true })).toBeVisible();
});

test("the chart says the values at a moment, by keyboard and with the mouse", async ({
  page,
  email,
}) => {
  await openReady(page, email);
  await chart(page).focus();
  await page.keyboard.press("End");
  await expect(chart(page)).toHaveAttribute(
    "aria-valuetext",
    "15:00:00. Users 0, Checkout p90 800 ms",
  );
  await chart(page).hover();
  await expect(chart(page)).toHaveAttribute("aria-valuetext", /^14:30:\d\d\. Users 1,500, /u);
});

test("a broken file has to be decided about, and an unknown one offers a way on", async ({
  page,
  email,
}) => {
  await openReady(page, email);
  const onBoard = button(page, put.button);
  await expect(onBoard).toBeDisabled();
  await expect(page.getByText(fill(put.decide, { name: "results-old.jtl" }))).toBeVisible();
  await button(page, about(text.files.useAnyway, "results-old.jtl")).click();
  await expect(page.getByText(words.files.usedAnyway)).toBeVisible();
  await button(page, about(words.files.change, "results-old.jtl")).click();
  await expect(onBoard).toBeDisabled();
  await button(page, about(text.files.leaveOut, "results-old.jtl")).click();
  await button(page, about(text.files.remove, "heap.hprof")).click();
  await expect(page.getByText("heap.hprof")).toHaveCount(0);
  await onBoard.click();
  await expect(page).toHaveURL(/\/demo\/checkout$/u);
  await expect(page.getByText(fill(put.done, { name: "Stress 2" }))).toBeVisible();
});

test("changing the SLA changes what is over it", async ({ page, email }) => {
  await openReady(page, email);
  await button(page, sla.changeSla).click();
  const p90 = page.getByRole("group", { name: sla.all, exact: true }).getByLabel(sla.fields.p90);
  await p90.fill("fast");
  await button(page, sla.save).click();
  await expect(p90).toBeFocused();
  await expect(page.getByText(sla.wrong.p90)).toBeVisible();
  await p90.fill("900");
  await button(page, sla.save).click();
  await expect(heading(page, sla.title)).toBeFocused();
  await expect(over(page)).toHaveText(fill(stats.overOf, { over: "5", all: "7" }));
});

test("the first run of a campaign asks for the SLA once", async ({ page, email }) => {
  await openReady(page, email, "?first=true");
  await button(page, about(text.files.leaveOut, "results-old.jtl")).click();
  await expect(page.getByText(put.sla)).toBeVisible();
  await expect(button(page, put.button)).toBeDisabled();
  await expect(page.getByLabel(sla.fields.average)).toHaveValue("");
  await expectAccessible(page);
  await page.getByLabel(sla.fields.average).fill("1,000");
  await page.getByLabel(sla.fields.p90).fill("2000");
  await page.getByLabel(sla.fields.failed).fill("0,5");
  await page.keyboard.press("Enter");
  await expect(over(page)).toHaveText(fill(stats.overOf, { over: "4", all: "7" }));
  await expect(
    page.getByText(`Login, ${fill(sla.brokenFailed, { failed: "0.9%" })}`),
  ).toBeVisible();
  await expect(button(page, put.button)).toBeEnabled();
});
