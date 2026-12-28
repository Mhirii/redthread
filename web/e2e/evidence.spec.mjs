/* Screenshots as evidence on the real board. */
import { randomUUID } from "node:crypto";

import {
  button,
  expect,
  expectAccessible,
  logIn,
  manage,
  openRun,
  password,
  test,
  text,
} from "./fixtures.mjs";

const words = text.board;
const said = words.adding.file;
const TITLE = "The pool is too small";
const SAYS = "All connections are in use.";
const fill = (line, values) => line.replaceAll(/\{(\w+)\}/g, (_, name) => values[name]);
const card = (page, title) => page.locator(".react-flow .card").filter({ hasText: title });
const toasts = (page) => page.getByRole("region", { name: text.toasts });
const panelOf = (page) => page.locator(".side-panel");
const picture = (page) =>
  panelOf(page).getByRole("img", { name: fill(words.panel.files.picture, { name: said.pasted }) });

test.use({ viewport: { width: 1440, height: 900 }, contextOptions: { reducedMotion: "reduce" } });

/** A board with one hypothesis, opened. */
async function openCard(page, email) {
  const run = await openRun(page, email);
  const { origin } = new URL(page.url());
  const { campaign } = (await (await page.request.get(`/api/runs/${run}`)).json()).run;
  const change = async (...ops) => {
    const reply = await page.request.post(`/api/campaigns/${campaign}/board/changes`, {
      data: { batch: randomUUID(), ops },
      headers: { Origin: origin },
    });
    expect(reply.status(), await reply.text()).toBe(200);
  };
  const [home, id] = [randomUUID(), randomUUID()];
  await change(
    { type: "add_problem", id: home, name: "Slow checkout", place: null },
    {
      type: "add_node",
      id,
      home: { problem: home, place: null },
      level: "internal",
      content: {
        title: TITLE,
        body: "Every request waits for one.",
        by_person: [],
        kind: {
          type: "root_cause",
          runs: [run],
          confirmed: null,
          left_out: null,
        },
      },
    },
    { type: "set_cause", id, confirmed: true },
  );
  await page.goto(`/campaigns/${campaign}/board`);
  await card(page, TITLE).click();
  await expect(panelOf(page)).toBeVisible();
  return { run, campaign, change };
}

/** Puts a file on the clipboard and pastes it, or drops it on an element. */
const give = (page, how, { name, type, content }) =>
  page.evaluate(
    async (what) => {
      const draw = async () => {
        const sheet = Object.assign(document.createElement("canvas"), { width: 640, height: 360 });
        const pen = sheet.getContext("2d");
        pen.fillStyle = "rgb(20, 60, 120)";
        pen.fillRect(0, 0, 640, 360);
        pen.fillStyle = "rgb(240, 200, 60)";
        for (let bar = 0; bar < 12; bar += 1) {
          pen.fillRect(30 + bar * 50, 330 - bar * 24, 32, bar * 24 + 10);
        }
        return new Promise((resolve) => {
          sheet.toBlob(resolve, what.type);
        });
      };
      const data = new DataTransfer();
      const file = new File([what.content ?? (await draw())], what.name, { type: what.type });
      data.items.add(file);
      const options = { bubbles: true, cancelable: true };
      if (what.how === "paste") {
        const event = new ClipboardEvent("paste", { ...options, clipboardData: data });
        document.body.dispatchEvent(event);
      } else {
        const event = new DragEvent("drop", { ...options, dataTransfer: data });
        document.querySelector(".side-panel").dispatchEvent(event);
      }
    },
    { how, name, type, content },
  );

/** The colour in the middle of the last bar, once it is drawn. */
const lastBar = (canvas) =>
  canvas.evaluate((sheet) => [
    sheet.width,
    ...sheet.getContext("2d").getImageData(596, 200, 1, 1).data.slice(0, 3),
  ]);

test("a pasted picture hangs under its card, for everyone, on the board and in the report", async ({
  page,
  browser,
  baseURL,
  address,
  email,
}) => {
  test.slow();
  const { run, campaign, change } = await openCard(page, email);
  await give(page, "paste", { name: "image.png", type: "image/png" });
  const form = page.getByRole("dialog");
  await expect(form).toBeVisible();
  // Nothing that only an AI can answer.
  await expect(form.getByRole("button", { name: said.ai, exact: true })).toHaveCount(0);
  await expect(form.getByText(said.hurry)).toHaveCount(0);
  await expectAccessible(page);
  await form.getByRole("button", { name: said.for, exact: true }).click();
  await form.getByLabel(said.shows).fill(SAYS);
  const { x, y, width, height } = await form.locator(".sketch").boundingBox();
  await page.mouse.move(x + width * 0.6, y + height * 0.3);
  await page.mouse.down();
  await page.mouse.move(x + width * 0.9, y + height * 0.6, { steps: 8 });
  await page.mouse.up();
  await page.getByRole("button", { name: said.add }).click();
  await expect(toasts(page).getByText(said.alone.one)).toBeVisible();

  const look = async (on) => {
    await expect(picture(on)).toBeVisible();
    await expect.poll(() => lastBar(picture(on))).toEqual([640, 240, 200, 60]);
    await expect(panelOf(on).getByText(SAYS)).toBeVisible();
    await expect(panelOf(on).locator(".file .stroke")).toHaveCount(1);
  };
  await look(page);
  await expectAccessible(page);

  const colleague = `e2e-${randomUUID()}@example.com`;
  manage(["user", "add", colleague], `${password}\n`);
  const found = await (await page.request.get(`/api/campaigns/${campaign}`)).json();
  const { workspace } = await (await page.request.get(`/api/projects/${found.project}`)).json();
  manage(["user", "set-role", colleague, workspace.name, "edit"]);
  const elsewhere = await browser.newContext({
    baseURL,
    extraHTTPHeaders: { "X-Forwarded-For": address },
    viewport: { width: 1440, height: 900 },
    reducedMotion: "reduce",
  });
  const other = await elsewhere.newPage();
  await other.goto("/login");
  await logIn(other, colleague);
  await other.goto(`/campaigns/${campaign}/board`);
  await other.reload();
  await card(other, TITLE).click();
  await look(other);

  // Its run doesn't list it.
  expect((await (await page.request.get(`/api/runs/${run}`)).json()).files).toEqual([]);

  // Gone, and back with its picture.
  const id = await panelOf(page).locator("button[data-file]").getAttribute("data-file");
  await change({ type: "remove_node", id });
  await expect(picture(page)).toHaveCount(0);
  await expect(picture(other)).toHaveCount(0);
  await elsewhere.close();
  await page.getByLabel(words.undo, { exact: true }).click();
  await look(page);

  await page.goto(`/campaigns/${campaign}/report`);
  await button(page, text.report.empty.write).click();
  await page.getByRole("article").getByRole("textbox").filter({ hasText: "Every request" }).click();
  const beside = page.getByRole("complementary", { name: text.report.beside.label });
  const shown = beside.getByRole("img", {
    name: fill(words.panel.files.picture, { name: said.pasted }),
  });
  await expect(shown).toBeVisible();
  await expect.poll(() => lastBar(shown)).toEqual([640, 240, 200, 60]);
});

test("a side left open stays open, and only pictures are taken", async ({ page, email }) => {
  await openCard(page, email);
  const log = { name: "server.log", type: "text/plain", content: "14:31 no memory left" };
  await give(page, "drop", log);
  await expect(toasts(page).getByText(fill(said.noPicture, { name: "server.log" }))).toBeVisible();
  await expect(page.getByRole("dialog")).toHaveCount(0);

  const asked = [];
  page.on("request", (request) => {
    if (request.url().endsWith("/board/requests") && request.method() === "POST") asked.push(1);
  });
  await give(page, "drop", { name: "Dashboard 2026-03-03 at 12.10.05.webp", type: "image/webp" });
  await expect(page.getByLabel(said.time)).toHaveValue("12:10");
  await page.getByRole("button", { name: said.add }).click();
  await expect(panelOf(page).getByText(said.guessedName)).toBeVisible();
  const files = panelOf(page).locator("button[data-file]");
  await expect(files).toHaveCount(1);
  await expect(files).not.toContainText(words.panel.files.forIt);
  expect(asked).toEqual([]);
});
