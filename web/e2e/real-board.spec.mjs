/* The board of a campaign, from the server. It can only be looked at so far. */
// oxlint-disable no-await-in-loop -- one thing after another, as a person does it
import { randomUUID } from "node:crypto";
import { createServer, request } from "node:http";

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
const canvas = (page) => page.getByRole("application", { name: words.keys });
const card = (page, title) => page.locator(".react-flow .card").filter({ hasText: title });

test.use({ viewport: { width: 1440, height: 900 }, contextOptions: { reducedMotion: "reduce" } });

/** Sends changes to a board, as another page of this person would. */
async function boardOf(page, email) {
  const run = await openRun(page, email);
  const { origin } = new URL(page.url());
  const found = await (await page.request.get(`/api/runs/${run}`)).json();
  const { campaign } = found.run;
  const change = async (...ops) => {
    const reply = await page.request.post(`/api/campaigns/${campaign}/board/changes`, {
      data: { batch: randomUUID(), ops },
      headers: { Origin: origin },
    });
    expect(reply.status(), await reply.text()).toBe(200);
  };
  return { run, campaign, change };
}

const problem = (id, name) => ({ type: "add_problem", id, name, place: null });

const hypothesis = (id, home, run, title) => ({
  type: "add_node",
  id,
  home: { problem: home, place: null },
  level: "internal",
  content: {
    title,
    body: "Every request waits for one.",
    by_person: [],
    kind: {
      type: "hypothesis",
      runs: [run],
      status: { type: "open" },
      would_settle: "",
      left_out: null,
    },
  },
});

/** The server, seen through something that can go away. */
async function inBetween(target) {
  const { hostname, port } = new URL(target);
  const server = createServer(({ method, url, headers }, reply) => {
    const passed = request(
      { hostname, port, method, path: url, headers: { ...headers, origin: target } },
      (answer) => {
        reply.writeHead(answer.statusCode, answer.headers);
        answer.pipe(reply);
      },
    );
    passed.on("error", () => reply.destroy());
    reply.on("close", () => passed.destroy());
    if (method === "GET") passed.end();
    else reply.req.pipe(passed);
  });
  const listen = (at) => new Promise((resolve) => server.listen(at, "localhost", resolve));
  await listen(0);
  const at = server.address().port;
  return {
    url: `http://localhost:${at}`,
    cut: () => server.closeAllConnections(),
    leave: () => {
      const left = new Promise((resolve) => server.close(resolve));
      server.closeAllConnections();
      return left;
    },
    comeBack: () => listen(at),
  };
}

test("a change shows on the open board", async ({ page, email }) => {
  const { run, campaign, change } = await boardOf(page, email);
  await page.goto(`/campaigns/${campaign}`);
  await page.getByRole("link", { name: words.open }).press("Enter");
  await expect(page.getByText(words.empty)).toBeVisible();
  await expectAccessible(page);

  // The first card comes without the page loading again.
  await page.evaluate(() => {
    document.querySelector("header").dataset.same = "";
  });
  const [home, one] = [randomUUID(), randomUUID()];
  await change(problem(home, "Slow checkout"), hypothesis(one, home, run, "The pool is too small"));
  await expect(card(page, "The pool is too small")).toBeVisible();
  await expect(page.getByText(words.empty)).toHaveCount(0);
  await expect(page.locator("header[data-same]")).toHaveCount(1);

  await change({ type: "edit_node", id: one, title: "The pool is full", body: null });
  await expect(card(page, "The pool is full")).toBeVisible();
  await change({ type: "remove_node", id: one });
  await expect(page.locator(".react-flow .card")).toHaveCount(0);
});

test("a board that lost its server is current again by itself", async ({
  page,
  email,
  baseURL,
}) => {
  const { campaign, change } = await boardOf(page, email);
  const id = randomUUID();
  const rename = async (name) => change({ type: "rename_problem", id, name });
  await change(problem(id, "Slow checkout"));
  const between = await inBetween(baseURL);
  try {
    await page.goto(`${between.url}/campaigns/${campaign}/board`);
    const heading = (name) => page.getByRole("heading", { name });
    await expect(heading("Slow checkout")).toBeVisible();

    await between.leave();
    await expect(page.getByText(words.notLive)).toBeVisible();
    await expectAccessible(page);
    await rename("Login fails");
    await between.comeBack();
    await expect(heading("Login fails")).toBeVisible();
    await expect(page.getByText(words.notLive)).toHaveCount(0);

    // And once the access token has ended.
    await page.context().clearCookies({ name: "redthread_access" });
    between.cut();
    await expect
      .poll(async () => (await page.context().cookies()).map(({ name }) => name))
      .toContain("redthread_access");
    await rename("Search is slow");
    await expect(heading("Search is slow")).toBeVisible();
  } finally {
    await between.leave();
  }
});

test("what the board can't do yet is not there", async ({ page, email }) => {
  const { run, campaign, change } = await boardOf(page, email);
  const [home, one, other] = [randomUUID(), randomUUID(), randomUUID()];
  await change(
    problem(home, "Slow checkout"),
    hypothesis(one, home, run, "The pool is too small"),
    hypothesis(other, home, run, "The index is missing"),
  );
  const sent = [];
  page.on("request", (one_) => {
    if (one_.method() !== "GET") sent.push(one_.url());
  });
  await page.goto(`/campaigns/${campaign}/board`);
  await expect(card(page, "The pool is too small")).toBeVisible();
  const { adding, reconcile, connect } = words;
  for (const name of [words.undo, words.redo, adding.card.open, words.tidy.name]) {
    await expect(button(page, name)).toHaveCount(0);
  }
  await expect(page.getByRole("button", { name: reconcile.upToDate })).toHaveCount(0);
  await expect(page.locator(".link-dot, .problem-edit")).toHaveCount(0);

  // By keyboard.
  await canvas(page).focus();
  await page.keyboard.press("ArrowRight");
  for (const key of ["c", "n", "a", "d", "ControlOrMeta+z", "ControlOrMeta+Shift+z"]) {
    await page.keyboard.press(key);
  }
  await page.keyboard.press("Alt+ArrowDown");
  await expect(page.getByRole("dialog")).toHaveCount(0);
  await expect(page.getByText(connect.cancel, { exact: true })).toHaveCount(0);

  // By mouse, by paste and by drop.
  const box = await card(page, "The pool is too small").boundingBox();
  await page.mouse.move(box.x + 100, box.y + 30);
  await page.mouse.down();
  await page.mouse.move(box.x + 300, box.y + 200, { steps: 4 });
  await page.mouse.up();
  await page.mouse.dblclick(1000, 700);
  await page.evaluate(() => {
    const data = new DataTransfer();
    data.items.add(new File(["x"], "gc.log", { type: "text/plain" }));
    const how = { bubbles: true, cancelable: true };
    document.dispatchEvent(new ClipboardEvent("paste", { ...how, clipboardData: data }));
    const target = document.querySelector(".react-flow .card");
    for (const type of ["dragover", "drop"]) {
      target.dispatchEvent(new DragEvent(type, { ...how, dataTransfer: data }));
    }
  });
  await expect(page.getByRole("dialog")).toHaveCount(0);

  // The opened card says everything and changes nothing.
  await card(page, "The pool is too small").click();
  const panel = page.locator(".side-panel");
  await expect(panel).toContainText("Every request waits for one.");
  await expect(panel).toContainText(words.panel.level.internal);
  await expect(panel.getByRole("tab")).toHaveCount(1);
  await expect(panel.getByRole("button")).toHaveCount(1);
  await expect(panel.locator("input, textarea, select, [role=combobox]")).toHaveCount(0);
  await expectAccessible(page);

  await page.keyboard.press("?");
  const keys = page.getByRole("dialog");
  await expect(keys).toContainText(words.keysList.move);
  for (const { undo, paste, connect: join, review } of [words.keysList]) {
    for (const line of [undo, paste, join, review]) await expect(keys).not.toContainText(line);
  }
  expect(sent).toEqual([]);
});

test("someone who may only look doesn't get the board", async ({ page, email, browser }) => {
  const { campaign } = await boardOf(page, email);
  const viewer = `e2e-${randomUUID()}@example.com`;
  manage(["user", "add", viewer], `${password}\n`);
  const { workspace } = await (async () => {
    const found = await (await page.request.get(`/api/campaigns/${campaign}`)).json();
    return (await page.request.get(`/api/projects/${found.project}`)).json();
  })();
  manage(["user", "set-role", viewer, workspace.name, "view"]);
  const context = await browser.newContext();
  const theirs = await context.newPage();
  await logIn(theirs, viewer);
  await theirs.goto(`/campaigns/${campaign}/board`);
  await expect(theirs.getByRole("heading", { name: text.notFound.title })).toBeVisible();
  await context.close();
});
