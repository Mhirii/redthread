/* The board of a campaign, from the server. */
// oxlint-disable no-await-in-loop -- one thing after another, as a person does it
import { randomUUID } from "node:crypto";
import { readFile } from "node:fs/promises";
import { createServer, request } from "node:http";

import {
  button,
  choose,
  expect,
  expectAccessible,
  jtl,
  logIn,
  manage,
  openRun,
  password,
  test,
  text,
} from "./fixtures.mjs";

const words = text.board;
const canvas = (page) => page.getByRole("application", { name: words.keys });
const toasts = (page) => page.getByRole("region", { name: text.toasts });
const fill = (line, values) => line.replaceAll(/\{(\w+)\}/g, (_, name) => values[name]);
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

const symptom = (id, home, run, title) => {
  const op = hypothesis(id, home, run, title);
  op.content.kind = { type: "symptom", run, time: null, measured: null, consequences: [] };
  return op;
};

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

/** Another person in the workspace of a campaign. */
async function add(page, campaign, email, role) {
  manage(["user", "add", email], `${password}\n`);
  const found = await (await page.request.get(`/api/campaigns/${campaign}`)).json();
  const { workspace } = await (await page.request.get(`/api/projects/${found.project}`)).json();
  manage(["user", "set-role", email, workspace.name, role]);
}

/** By search, which leaves the keyboard on the card. */
async function goTo(page, title) {
  const search = page.getByRole("searchbox", { name: words.find });
  await search.fill(title);
  await search.press("Enter");
  await expect(card(page, title)).toHaveAttribute("data-current", "true");
  await canvas(page).press("Escape");
}

async function addByKey(page, title) {
  await canvas(page).press("n");
  await expect(page.getByLabel(words.adding.card.asks.hypothesis)).toBeFocused();
  await page.keyboard.type(title);
  await page.keyboard.press("Enter");
  await expect(card(page, title)).toBeVisible();
}

test("a change shows on the open board", async ({ page, email }) => {
  const { run, campaign, change } = await boardOf(page, email);
  await page.goto(`/campaigns/${campaign}`);
  await page.getByRole("link", { name: text.bar.board, exact: true }).press("Enter");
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

test("two people work on one board", async ({ page, email, browser }) => {
  const { run, campaign, change } = await boardOf(page, email);
  const [home, other, one] = [randomUUID(), randomUUID(), randomUUID()];
  await change(
    problem(home, "Slow checkout"),
    problem(other, "Login fails"),
    hypothesis(one, home, run, "The pool is too small"),
    symptom(randomUUID(), home, run, "Checkout is slow"),
  );
  const colleague = `e2e-${randomUUID()}@example.com`;
  await add(page, campaign, colleague, "edit");
  const context = await browser.newContext({ viewport: { width: 1440, height: 900 } });
  const theirs = await context.newPage();
  await logIn(theirs, colleague);
  await Promise.all([page, theirs].map((each) => each.goto(`/campaigns/${campaign}/board`)));
  await expect(card(theirs, "The pool is too small")).toBeVisible();

  // Added.
  await card(page, "The pool is too small").waitFor();
  await addByKey(page, "The index is missing");
  await expect(theirs.getByText(fill(words.problem.ideasOpen, { count: 2 }))).toBeVisible();

  // Connected, so it can't be connected that way again.
  await goTo(page, "The index is missing");
  await page.keyboard.press("c");
  await page.keyboard.press("ArrowLeft");
  await expect(card(page, "Checkout is slow")).toHaveAttribute("data-current", "true");
  await page.keyboard.press("Enter");
  const line = fill(words.connect.explains, {
    from: "The index is missing",
    to: "Checkout is slow",
  });
  await expect(toasts(page).getByText(line)).toBeVisible();
  await goTo(theirs, "The index is missing");
  await theirs.keyboard.press("c");
  await expect(theirs.getByText(words.connect.cancel, { exact: true })).toBeVisible();
  await expect(card(theirs, "Checkout is slow")).toHaveAttribute("data-faded", "true");
  await theirs.keyboard.press("Escape");

  // Said, and both see it in the history of the card too.
  const { discussion, history, tab } = words.panel;
  for (const each of [page, theirs]) {
    await goTo(each, "The index is missing");
    await canvas(each).press("Enter");
    await each.getByRole("tab", { name: tab.discussion }).click();
    await expect(each.getByText(discussion.none)).toBeVisible();
  }
  await page.getByRole("textbox", { name: discussion.write }).fill("It has none since May.");
  await button(page, discussion.send).click();
  await expect(theirs.locator(".side-panel")).toContainText("It has none since May.");
  await expectAccessible(theirs);
  await theirs.getByRole("tab", { name: tab.history }).click();
  const happened = theirs.getByRole("list", { name: history.title }).getByRole("listitem");
  await expect(happened).toHaveCount(2);
  await button(page, words.panel.ruleOut).click();
  await page.keyboard.type("It is there");
  await page.keyboard.press("Enter");
  await expect(happened).toHaveCount(3);
  await expect(happened.first()).toContainText("It is there");
  await expectAccessible(theirs);
  await page.keyboard.press("Escape");
  await theirs.keyboard.press("Escape");

  // Confirmed.
  await goTo(page, "The pool is too small");
  await page.keyboard.press("Enter");
  await button(page, words.panel.confirm).click();
  await expect(card(theirs, "The pool is too small")).toHaveAttribute("data-state", "confirmed");
  await page.keyboard.press("Escape");

  // Moved to the other problem, while the colleague has it open.
  await goTo(theirs, "The pool is too small");
  await theirs.keyboard.press("Enter");
  await goTo(page, "The pool is too small");
  await page.keyboard.press("Enter");
  await page.getByRole("combobox", { name: words.problem.part }).click();
  await page.getByRole("option", { name: "Login fails" }).click();
  await expect(theirs.getByRole("combobox", { name: words.problem.part })).toHaveText(
    "Login fails",
  );

  // The colleague changed it since, so it isn't taken back, and the line says who did.
  await theirs.keyboard.press("Escape");
  await goTo(theirs, "The pool is too small");
  await theirs.keyboard.press("Enter");
  await theirs.getByRole("combobox", { name: words.problem.part }).click();
  await theirs.getByRole("option", { name: "Slow checkout" }).click();
  const part = page.getByRole("combobox", { name: words.problem.part });
  await expect(part).toHaveText("Slow checkout");
  await page.keyboard.press("Escape");
  await canvas(page).press("ControlOrMeta+z");
  const said = fill(words.panel.saved.changedBy, {
    who: colleague,
    item: "The pool is too small",
  });
  await expect(toasts(page).getByText(said)).toBeVisible();
  await context.close();
});

test("a colleague's change in the middle of a move loses nothing", async ({ page, email }) => {
  const { run, campaign, change } = await boardOf(page, email);
  const [home, one, other] = [randomUUID(), randomUUID(), randomUUID()];
  await change(
    problem(home, "Slow checkout"),
    hypothesis(one, home, run, "The pool is too small"),
    hypothesis(other, home, run, "The index is missing"),
  );
  await page.goto(`/campaigns/${campaign}/board`);
  const title = "The pool is too small";
  await goTo(page, title);
  const place = async () => {
    const box = await card(page, title).boundingBox();
    const head = await page.getByRole("heading", { name: "Slow checkout" }).boundingBox();
    return { x: Math.round(box.x - head.x), y: Math.round(box.y - head.y) };
  };
  const renamed = async (name) => {
    await change({ type: "edit_node", id: other, title: name, body: null });
    await expect(card(page, name)).toBeVisible();
  };

  // By mouse.
  const before = await place();
  const { x, y } = await card(page, title).boundingBox();
  await page.mouse.move(x + 100, y + 30);
  await page.mouse.down();
  await page.mouse.move(x + 160, y + 30, { steps: 6 });
  await renamed("The index is gone");
  await expect(page.locator(".lands")).toBeVisible();
  await page.mouse.move(x + 180, y + 30, { steps: 2 });
  await page.mouse.up();
  await expect(toasts(page).getByText(words.moved.card, { exact: true })).toBeVisible();
  const moved = await place();
  expect(moved.x).toBeGreaterThan(before.x);

  // By keyboard.
  await page.keyboard.down("Alt");
  await page.keyboard.press("ArrowRight");
  await page.keyboard.press("ArrowRight");
  await renamed("The index is back");
  await page.keyboard.press("ArrowRight");
  const saved = page.waitForResponse((reply) => reply.url().endsWith("/board/changes"));
  await page.keyboard.up("Alt");
  expect((await saved).status()).toBe(200);
  await expect.poll(async () => (await place()).x).toBeGreaterThan(moved.x);
  const last = await place();

  await page.reload();
  await expect(card(page, title)).toBeVisible();
  await expect.poll(place).toEqual(last);
});

test("a change that is refused goes away again, and a line says why", async ({ page, email }) => {
  const { run, campaign, change } = await boardOf(page, email);
  const [home, one] = [randomUUID(), randomUUID()];
  await change(problem(home, "Slow checkout"), hypothesis(one, home, run, "The pool is too small"));
  await page.goto(`/campaigns/${campaign}/board`);
  await goTo(page, "The pool is too small");
  await page.route("**/board/changes", async (route) => {
    // It shows at once, before the server said anything.
    await expect(card(page, "The index is missing")).toBeVisible();
    await route.fulfill({ status: 422, json: { error: "wrong_home" } });
  });
  await page.keyboard.press("n");
  await expect(page.getByLabel(words.adding.card.asks.hypothesis)).toBeFocused();
  await page.keyboard.type("The index is missing");
  await page.keyboard.press("Enter");
  await expect(toasts(page).getByText(text.errors.wrong_home)).toBeVisible();
  await expect(card(page, "The index is missing")).toHaveCount(0);
  await expect(card(page, "The pool is too small")).toBeVisible();
});

test("a lost request keeps its place, and a colleague never replaces what is being typed", async ({
  page,
  email,
}) => {
  const { run, campaign, change } = await boardOf(page, email);
  const [home, one] = [randomUUID(), randomUUID()];
  await change(problem(home, "Slow checkout"), hypothesis(one, home, run, "The pool is too small"));
  await page.goto(`/campaigns/${campaign}/board`);
  await goTo(page, "The pool is too small");
  await page.keyboard.press("Enter");
  const opened = page.locator(".side-panel");
  const title = opened.getByRole("textbox", { name: words.panel.title });

  // The second one waits until the first is there, or the first would win.
  await page.route("**/board/changes", async (route) => route.abort(), { times: 1 });
  const saved = [];
  page.on("requestfinished", (sent) => {
    if (sent.url().endsWith("/board/changes")) saved.push(sent.postDataJSON().ops[0].title);
  });
  for (const name of ["The pool is full", "The pool is empty"]) {
    await title.fill(name);
    await title.press("Enter");
  }
  await expect.poll(() => saved).toEqual(["The pool is full", "The pool is empty"]);
  await expect(title).toHaveValue("The pool is empty");

  const body = opened.getByRole("textbox", { name: words.panel.text });
  await body.fill("Half a sentence");
  await change({ type: "edit_node", id: one, title: "The pool is gone", body: "All of it." });
  await expect(title).toHaveValue("The pool is gone");
  await expect(body).toHaveValue("Half a sentence");
  await expect(body).toBeFocused();
});

test("the work on a board, by keyboard, is there after a reload", async ({ page, email }) => {
  const { campaign } = await boardOf(page, email);
  const { panel } = words;
  const opened = page.locator(".side-panel");
  const saved = (line) => expect(toasts(page).getByText(line, { exact: true })).toBeVisible();
  await page.goto(`/campaigns/${campaign}/board`);
  await expect(page.getByText(words.addFirst)).toBeVisible();
  await addByKey(page, "The pool is too small");

  // Written.
  await goTo(page, "The pool is too small");
  await page.keyboard.press("Enter");
  const title = opened.getByRole("textbox", { name: panel.title });
  await title.fill("The pool is full");
  await title.press("Enter");
  await saved(panel.saved.title);
  const body = opened.getByRole("textbox", { name: panel.text });
  await body.fill("Every request waits for one.");
  await body.blur();
  await saved(panel.saved.text);

  // Ruled out, opened again, confirmed, taken back and done again.
  await button(page, panel.ruleOut).press("Enter");
  await page.keyboard.type("Too short to matter");
  await page.keyboard.press("Enter");
  await expect(card(page, "The pool is full")).toHaveAttribute("data-state", "ruled_out");
  await button(page, panel.reopen).press("Enter");
  await button(page, panel.confirm).press("Enter");
  await expect(card(page, "The pool is full")).toHaveAttribute("data-state", "confirmed");
  await page.keyboard.press("ControlOrMeta+z");
  await expect(card(page, "The pool is full")).toHaveAttribute("data-state", "open");
  await page.keyboard.press("ControlOrMeta+Shift+z");
  await expect(card(page, "The pool is full")).toHaveAttribute("data-state", "confirmed");

  // Shown to the client, after the question.
  await opened.getByRole("combobox", { name: panel.level.label }).press("Enter");
  await page.getByRole("option", { name: panel.level.client }).press("Enter");
  await button(page, panel.publish.confirm).press("Enter");
  await saved(panel.saved.public);
  await expectAccessible(page);

  // The problem is renamed, and a note is kept private.
  await button(page, words.problem.change).press("Enter");
  await page.getByLabel(words.problem.name, { exact: true }).fill("Checkout crawls");
  await page.keyboard.press("Enter");
  await expect(page.getByRole("heading", { name: "Checkout crawls" })).toBeVisible();
  await page.keyboard.press("Escape");
  await button(page, words.adding.card.open).press("Enter");
  await button(page, words.kinds.note).press("Enter");
  await page.getByLabel(words.adding.card.asks.note, { exact: true }).fill("Ask about it");
  // The card shows before the server has it, and a reload would stop it on its way.
  const stored = page.waitForResponse(
    (reply) =>
      reply.url().endsWith("/board/changes") &&
      reply.request().postData()?.includes("Ask about it"),
  );
  await page.keyboard.press("Enter");
  await expect(card(page, "Ask about it")).toHaveAttribute("aria-label", /Private\.$/);
  expect((await stored).status()).toBe(200);

  await page.reload();
  await expect(page.getByRole("heading", { name: "Checkout crawls" })).toBeVisible();
  await goTo(page, "Ask about it");
  await expect(card(page, "Ask about it")).toHaveAttribute("aria-label", /Private\.$/);
  await goTo(page, "The pool is full");
  await expect(card(page, "The pool is full")).toHaveAttribute("data-state", "confirmed");
  await page.keyboard.press("Enter");
  await expect(opened).toContainText("Every request waits for one.");
  await expect(opened.getByRole("combobox", { name: panel.level.label })).toHaveText(
    panel.level.client,
  );
});

const recommendation = (id, home, title) => {
  const op = hypothesis(id, home, null, title);
  op.content.body = "";
  op.content.kind = { type: "recommendation", status: "open", effort: "", values: [] };
  return op;
};

test("a new card is about the run of the chosen one, and the header names the campaign", async ({
  page,
  email,
}) => {
  const { run, campaign, change } = await boardOf(page, email);
  const { origin } = new URL(page.url());
  const second = await page.request.post(`/api/campaigns/${campaign}/runs`, {
    data: { name: "Peak", kind: null },
    headers: { Origin: origin },
  });
  expect(second.status()).toBe(201);
  const home = randomUUID();
  await change(problem(home, "Slow login"), symptom(randomUUID(), home, run, "Login is slow"));
  await page.goto(`/campaigns/${campaign}/board`);
  await expect(page.getByRole("heading", { level: 1 })).toHaveText("Checkout Q3");
  const chosen = page.getByRole("dialog").getByRole("combobox", { name: words.adding.card.run });
  await goTo(page, "Login is slow");
  await canvas(page).press("n");
  await expect(chosen).toContainText("Run 1");
});

test("a problem says whether it is explained", async ({ page, email }) => {
  const { run, campaign, change } = await boardOf(page, email);
  const [search, login, idea] = [randomUUID(), randomUUID(), randomUUID()];
  await change(
    problem(search, "Slow search"),
    symptom(randomUUID(), search, run, "Search is slow"),
    problem(login, "Slow login"),
    symptom(randomUUID(), login, run, "Login is slow"),
    hypothesis(idea, login, run, "The pool is too small"),
  );
  await change(
    { type: "set_role", id: idea, role: "root_cause" },
    { type: "set_cause", id: idea, confirmed: true },
  );
  await page.goto(`/campaigns/${campaign}/board`);
  const line = (name) =>
    page
      .locator(".problem", { has: page.getByText(name, { exact: true }) })
      .locator(".problem-line");
  const { unexplained, explained } = words.problem;
  await expect(line("Slow search")).toHaveText(unexplained);
  await expect(line("Slow login")).toHaveText(fill(explained, { cause: "The pool is too small" }));
});

test("one press makes the root cause, and what fixes it is in the report", async ({
  page,
  email,
}) => {
  const { run, campaign, change } = await boardOf(page, email);
  const start = Date.UTC(2026, 2, 3, 9);
  const lines = Array.from({ length: 60 }, (_, at) => `${start + at * 1000},250,Pay,T 1-1,true`);
  await choose(page, jtl("load.jtl", lines));
  const analysis = async () => (await page.request.get(`/api/runs/${run}/analysis`)).json();
  await expect.poll(async () => (await analysis()).result, { timeout: 60_000 }).toBeTruthy();

  const [home, seen, idea, fix] = [randomUUID(), randomUUID(), randomUUID(), randomUUID()];
  const by = { type: "person" };
  await change(
    problem(home, "Slow checkout"),
    symptom(seen, home, run, "Checkout is slow"),
    hypothesis(idea, home, run, "The pool is too small"),
    recommendation(fix, home, "Give it forty connections"),
    {
      type: "add_link",
      id: randomUUID(),
      from: idea,
      to: seen,
      level: "internal",
      content: { kind: "causes", rationale: "", rationale_by: by, side_by: by },
    },
  );
  await page.goto(`/campaigns/${campaign}/board`);
  const cause = card(page, "The pool is too small");
  const threads = page.locator(".wires-over .thread");
  await expect(cause).toBeVisible();
  await expect(threads).toHaveCount(0);

  // Not before it is the root cause.
  await goTo(page, "Give it forty connections");
  await page.keyboard.press("c");
  await expect(toasts(page).getByText(words.connect.notYetCause)).toBeVisible();

  // From an open one.
  const { panel } = words;
  await goTo(page, "The pool is too small");
  await page.keyboard.press("Enter");
  await button(page, panel.isCause).click();
  await expect(toasts(page).getByText(panel.saved.rootCause)).toBeVisible();
  await expect(cause).toContainText(words.kinds.root_cause);
  await expect(cause).toHaveAttribute("data-state", "confirmed");
  await expect(threads).toHaveCount(1);
  await expect(button(page, panel.isCause)).toHaveCount(0);
  await expectAccessible(page);

  // From a confirmed one, and back in one step.
  await page.keyboard.press("ControlOrMeta+z");
  await expect(cause).toHaveAttribute("data-state", "open");
  await expect(threads).toHaveCount(0);
  await button(page, panel.confirm).click();
  await expect(cause).toHaveAttribute("data-state", "confirmed");
  await button(page, panel.isCause).click();
  await expect(cause).toContainText(words.kinds.root_cause);
  await page.keyboard.press("ControlOrMeta+z");
  await expect(cause).toContainText(words.kinds.hypothesis);
  await expect(cause).toHaveAttribute("data-state", "confirmed");
  await button(page, panel.isCause).click();
  await expect(threads).toHaveCount(1);
  await page.keyboard.press("Escape");

  // Now what fixes it can be linked.
  await goTo(page, "Give it forty connections");
  await page.keyboard.press("c");
  await cause.click();
  const line = fill(words.connect.fixes, {
    from: "Give it forty connections",
    to: "The pool is too small",
  });
  await expect(toasts(page).getByText(line)).toBeVisible();

  await page.goto(`/campaigns/${campaign}`);
  await button(page, text.report.file.open).click();
  const file = page.waitForEvent("download");
  await button(page, text.report.file.download).click();
  const report = await readFile(await (await file).path(), "utf8");
  const under = report.slice(report.indexOf("### 1. The pool is too small"));
  expect(under).toContain("Give it forty connections");
});

test("the board takes pictures, but no log yet", async ({ page, email }) => {
  const { run, campaign, change } = await boardOf(page, email);
  const [home, one] = [randomUUID(), randomUUID()];
  await change(problem(home, "Slow checkout"), hypothesis(one, home, run, "The pool is too small"));
  await page.goto(`/campaigns/${campaign}/board`);
  await expect(card(page, "The pool is too small")).toBeVisible();

  // By paste and by drop.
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

  await card(page, "The pool is too small").click();
  const panel = page.locator(".side-panel");
  await expect(panel).toContainText("Every request waits for one.");
  await expect(panel.locator("input[type=file]")).toHaveCount(1);
  await expectAccessible(page);

  await page.keyboard.press("?");
  const keys = page.getByRole("dialog");
  await expect(keys).toContainText(words.keysList.undo);
  await expect(keys).toContainText(words.keysList.paste);
});

const item = (id) => ({ type: "node", id });

test("someone who may only look sees what is shared, and nothing to change it", async ({
  page,
  email,
  browser,
}) => {
  const { run, campaign, change } = await boardOf(page, email);
  const [home, shown] = [randomUUID(), randomUUID()];
  await change(
    problem(home, "Slow checkout"),
    symptom(shown, home, run, "Checkout is slow"),
    hypothesis(randomUUID(), home, run, "The pool is too small"),
  );
  const viewer = `e2e-${randomUUID()}@example.com`;
  await add(page, campaign, viewer, "view");
  const context = await browser.newContext({ viewport: { width: 1440, height: 900 } });
  const theirs = await context.newPage();
  await logIn(theirs, viewer);
  await theirs.goto(`/campaigns/${campaign}`);
  await expect(theirs.getByText(words.nothingShared)).toBeVisible();
  await expect(theirs).toHaveURL(new RegExp(`/campaigns/${campaign}/board$`, "u"));
  await expectAccessible(theirs);

  // It shows up on their open page, alone.
  await change({ type: "verify", item: item(shown) }, { type: "publish", item: item(shown) });
  await expect(card(theirs, "Checkout is slow")).toBeVisible();
  await expect(theirs.locator(".react-flow .card")).toHaveCount(1);
  await goTo(theirs, "Checkout is slow");
  for (const key of ["n", "p", "c", "e", "Delete", "Control+z"]) await theirs.keyboard.press(key);
  await expect(theirs.getByRole("dialog")).toHaveCount(0);
  await expect(theirs.locator("textarea")).toHaveCount(0);

  await canvas(theirs).press("Enter");
  const panel = theirs.locator(".side-panel");
  const { tab, level } = words.panel;
  await expect(panel).toContainText("Every request waits for one.");
  await expect(panel.getByRole("tab", { name: tab.discussion })).toHaveCount(0);
  await expect(panel.getByRole("textbox")).toHaveCount(0);
  await expect(panel.getByText(level.client, { exact: true })).toHaveCount(0);
  await panel.getByRole("tab", { name: tab.history }).click();
  await expect(panel.getByRole("listitem")).not.toHaveCount(0);
  await expectAccessible(theirs);

  // What changes stays hidden until someone checks it.
  await change({ type: "edit_node", id: shown, title: null, body: "Twenty connections." });
  await change({ type: "add_problem", id: randomUUID(), name: "Login fails", place: null });
  await expect(panel).not.toContainText("Twenty connections.");
  await change({ type: "verify", item: item(shown) });
  await panel.getByRole("tab", { name: tab.measurements }).click();
  await expect(panel).toContainText("Twenty connections.");

  // The numbers of the whole run aren't theirs, so nothing asks for them.
  const asked = [];
  theirs.on("request", (one) => asked.push(new URL(one.url()).pathname));
  await theirs.goto(`/campaigns/${campaign}/board?run=1`);
  await expect(card(theirs, "Checkout is slow")).toBeVisible();
  const { strip } = words;
  await expect(theirs.getByRole("region", { name: strip.label.replace("{run}", "") })).toHaveCount(
    0,
  );
  expect(asked.filter((one) => one.endsWith("/analysis"))).toEqual([]);

  await change({ type: "set_level", item: item(shown), level: "internal" });
  await expect(theirs.getByText(words.nothingShared)).toBeVisible();
  await context.close();
});
