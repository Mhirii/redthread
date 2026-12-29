/* New run on the real upload: files go to the server and S3, and a worker reads them. */
import { readFileSync } from "node:fs";
import path from "node:path";
import { crc32, deflateRawSync } from "node:zlib";

import {
  button,
  expect,
  expectAccessible,
  choose,
  heading,
  jtl,
  openRun,
  openTab,
  test,
  text,
} from "./fixtures.mjs";

const samples = path.resolve(import.meta.dirname, "../../crates/testgen/samples");
const sample = (name) => ({
  name,
  mimeType: "application/octet-stream",
  buffer: readFileSync(path.join(samples, name)),
});
const rowOf = (page, name) =>
  page
    .getByRole("list", { name: text.files.title })
    .getByRole("listitem")
    .filter({ hasText: name });

// The page offers the timezone of whoever looks at it.
test.use({ timezoneId: "Europe/Zurich" });

/** A .zip with these files, each packed or as it is. */
function zipped(name, inside, isPacked = false) {
  const files = [];
  const list = [];
  let start = 0;
  for (const { name: one, buffer } of inside) {
    const called = Buffer.from(one);
    const data = isPacked ? deflateRawSync(buffer) : buffer;
    const about = Buffer.alloc(26);
    about.writeUInt16LE(20, 0);
    about.writeUInt16LE(isPacked ? 8 : 0, 4);
    about.writeUInt32LE(crc32(buffer), 10);
    about.writeUInt32LE(data.length, 14);
    about.writeUInt32LE(buffer.length, 18);
    about.writeUInt16LE(called.length, 22);
    const made = Buffer.from([20, 0]);
    const place = Buffer.alloc(14);
    place.writeUInt32LE(start, 10);
    list.push(Buffer.from("PK\x01\x02"), made, about, place, called);
    const file = Buffer.concat([Buffer.from("PK\x03\x04"), about, called, data]);
    files.push(file);
    start += file.length;
  }
  const all = Buffer.concat(list);
  const end = Buffer.alloc(22);
  end.write("PK\x05\x06", "latin1");
  end.writeUInt16LE(inside.length, 8);
  end.writeUInt16LE(inside.length, 10);
  end.writeUInt32LE(all.length, 12);
  end.writeUInt32LE(start, 16);
  return { name, mimeType: "application/zip", buffer: Buffer.concat([...files, all, end]) };
}

/** Three parts of 8 MiB, the last one short. */
const big = (name) =>
  jtl(
    name,
    Array.from({ length: 480_000 }, () => "1772528400000,12,Pay,Buyers 1-1,true"),
  );

test("a script and its results are dropped, uploaded, read and shown", async ({ page, email }) => {
  await openRun(page, email);
  await openTab(page, "files");
  await expect(heading(page, text.files.drop)).toBeVisible();
  await expectAccessible(page);

  const content = ["structure.jtl", "structure.jmx"].map((name) => ({
    name,
    body: readFileSync(path.join(samples, name), "utf8"),
  }));
  const data = await page.evaluateHandle((files) => {
    const transfer = new DataTransfer();
    for (const { name, body } of files) transfer.items.add(new File([body], name));
    return transfer;
  }, content);
  // Without this answer, a browser opens the file instead of dropping it.
  const isTaken = await page.locator("main").evaluate((main, dataTransfer) => {
    const over = { bubbles: true, cancelable: true, dataTransfer };
    return !main.dispatchEvent(new DragEvent("dragover", over));
  }, data);
  expect(isTaken).toBe(true);
  await page.locator("main").dispatchEvent("drop", { dataTransfer: data });

  await expect(
    rowOf(page, "structure.jtl").getByText(/^\d+ requests\. CSV, comma, with header\.$/),
  ).toBeVisible({ timeout: 20_000 });
  await expect(rowOf(page, "structure.jmx").getByText(/^\d+ elements\.$/)).toBeVisible();
  await expectAccessible(page);

  // The name comes from the file until someone says otherwise.
  const name = page.getByLabel(text.runs.name);
  await expect(name).toHaveValue("Structure");
  await expect(page.getByText(text.runs.guess)).toBeVisible();
  await button(page, text.runs.kinds.load).click();
  await button(page, text.runs.save).click();
  await expect(heading(page, "Structure")).toBeVisible();
  await expect(page.getByText(text.runs.guess)).toBeHidden();
});

test("a new run opens with its name in sight", async ({ page, email }) => {
  await page.setViewportSize({ width: 1280, height: 800 });
  await openRun(page, email);
  await page.getByRole("link", { name: "Checkout Q3" }).click();
  await button(page, text.runs.new).click();
  await expect(heading(page, "Run 2")).toBeFocused();
  await expect(page.getByRole("group", { name: text.runs.kind })).toBeAttached();
  await expect(heading(page, "Run 2")).toBeInViewport({ ratio: 1 });
});

test("a zip says itself that it holds results", async ({ page, email }) => {
  await openRun(page, email);
  await openTab(page, "files");
  const inside = jtl("inside.jtl", ["1772528400000,12,Pay,Buyers 1-1,true"]);
  await choose(page, zipped("results.zip", [inside]));
  await expect(rowOf(page, "results.jtl.zip")).toContainText("1 request.", { timeout: 20_000 });
});

test("a zip with results, script and log gives the same run as the three files", async ({
  page,
  email,
}) => {
  const log = {
    name: "jmeter.log",
    mimeType: "text/plain",
    buffer: Buffer.from("2026-03-03 09:00:00,000 INFO o.a.j.JMeter: Version 5.6.3\n"),
  };
  const files = [sample("structure.jtl"), sample("structure.jmx"), log];
  const resultOf = async (run, chosen) => {
    await openTab(page, "files");
    await choose(page, ...chosen);
    const said = [/^\d+ requests\./, /^\d+ elements\.$/, /^1 entry in the log\.$/];
    const lines = said.map((one) => expect(page.getByText(one)).toBeVisible({ timeout: 20_000 }));
    await Promise.all(lines);
    const analysis = async () => (await page.request.get(`/api/runs/${run}/analysis`)).json();
    await expect.poll(async () => (await analysis()).result, { timeout: 60_000 }).toBeTruthy();
    return (await analysis()).result;
  };
  const alone = await resultOf(await openRun(page, email), files);
  await page.getByRole("link", { name: "Checkout Q3" }).click();
  await button(page, text.runs.new).click();
  await expect(heading(page, "Run 2")).toBeVisible();
  const other = { name: "report/index.html", buffer: Buffer.from("<html/>") };
  const inFolder = files.map(({ name, buffer }) => ({ name: `out/${name}`, buffer }));
  const second = /runs\/([^/?#]+)/u.exec(page.url())[1];
  const together = await resultOf(second, [zipped("run.zip", [...inFolder, other], true)]);
  expect(together).toEqual(alone);
  await expect(rowOf(page, "run.zip")).toContainText("Left out of this ZIP: report/index.html.");
  await expect(rowOf(page, "structure.jtl.gz")).toBeVisible();
});

test("a zip without results says what is missing", async ({ page, email }) => {
  await openRun(page, email);
  await openTab(page, "files");
  const others = ["a.html", "b.txt"].map((name) => ({ name, buffer: Buffer.from("nothing") }));
  await choose(page, zipped("report.zip", others));
  await expect(page.getByText(text.files.zip.nothing)).toBeVisible();
  await choose(page, zipped("plan.zip", [sample("structure.jmx"), ...others]));
  await expect(page.getByText(text.files.zip.noResults)).toBeVisible();
  await expectAccessible(page);
});

test("a file is chosen, left out and taken back with the keyboard alone", async ({
  page,
  email,
}) => {
  await openRun(page, email);
  await openTab(page, "files");
  const picker = page.waitForEvent("filechooser");
  await button(page, text.files.choose).focus();
  await page.keyboard.press("Enter");
  await (await picker).setFiles([jtl("stress.jtl", ["1772528400000,12,Pay,Buyers 1-1,true"])]);
  const row = rowOf(page, "stress.jtl");
  await expect(row.getByText("1 request. CSV, comma, with header.")).toBeVisible({
    timeout: 20_000,
  });
  await expect(button(page, text.runs.kinds.stress)).toHaveAttribute("aria-pressed", "true");
  // Both the name and the type.
  await expect(page.getByText(text.runs.guess)).toHaveCount(2);

  await row.getByRole("button", { name: text.files.leaveOut }).focus();
  await page.keyboard.press("Enter");
  await expect(row.getByText(text.files.leftOut)).toBeVisible();
  await expect(row.getByRole("button", { name: text.files.useIt })).toBeFocused();
  await page.keyboard.press("Enter");
  await expect(row.getByText("1 request. CSV, comma, with header.")).toBeVisible();
});

test("files that can't be used say why, and what to do", async ({ page, email }) => {
  await openRun(page, email);
  await openTab(page, "files");
  const good = "1772528400000,12,Pay,Buyers 1-1,true";
  await choose(
    page,
    jtl("broken.jtl", [good, "nonsense", good]),
    jtl("dates.jtl", ["03/04/2026 10:00:00,12,Pay,Buyers 1-1,true"]),
    { name: "notes.jmx", mimeType: "text/plain", buffer: Buffer.from("<html></html>") },
    { name: "heap.hprof", mimeType: "text/plain", buffer: Buffer.from("x") },
  );
  await expect(rowOf(page, "heap.hprof")).toContainText(text.errors.unsupported_file);
  await expect(rowOf(page, "notes.jmx")).toContainText(
    "Line 1 doesn't look like a JMeter script.",
    { timeout: 20_000 },
  );
  await expect(rowOf(page, "broken.jtl")).toContainText(
    "1 of 3 lines are broken, the first on line 3.",
    { timeout: 20_000 },
  );
  await expectAccessible(page);

  await rowOf(page, "heap.hprof").getByRole("button", { name: text.files.remove }).click();
  await expect(rowOf(page, "heap.hprof")).toHaveCount(0);

  await expect(page.getByLabel(text.runs.name)).toHaveValue("");
  await rowOf(page, "broken.jtl")
    .getByRole("button", { name: text.files.useAnyway })
    .press("Enter");
  // The button goes away, and its row stays.
  await expect(rowOf(page, "broken.jtl")).toBeFocused();
  await expect(rowOf(page, "broken.jtl")).toContainText("2 requests.", { timeout: 20_000 });
  await expect(rowOf(page, "dates.jtl")).toContainText(
    "could start with the day or with the month",
  );
  await rowOf(page, "dates.jtl").getByRole("button", { name: text.files.dayFirst }).click();
  await expect(rowOf(page, "dates.jtl")).toContainText("1 request.", { timeout: 20_000 });
  await expect(page.getByText("The dates in dates.jtl start with the day")).toBeVisible();
  // There is no month 23, so nothing was guessed here.
  await choose(page, jtl("clear.jtl", ["23/04/2026 10:00:00,12,Pay,Buyers 1-1,true"]));
  await expect(page.getByText("The times in clear.jtl are in UTC")).toBeVisible({
    timeout: 20_000,
  });
  await expect(page.getByText("The dates in clear.jtl")).toHaveCount(0);
  await expect(page.getByText("The times in dates.jtl are in UTC")).toBeVisible();
  await page
    .getByRole("listitem")
    .filter({ hasText: "The times in clear.jtl are in UTC" })
    .getByRole("button", { name: "Use Europe/Zurich instead" })
    .click();
  await expect(page.getByText("The times in clear.jtl are in Europe/Zurich")).toBeVisible({
    timeout: 20_000,
  });
  // The only one that still needs a person is on top.
  await expect(
    page
      .getByRole("listitem")
      .filter({ hasText: /\.(jtl|jmx)/u })
      .first(),
  ).toContainText("notes.jmx");
});

test("an upload that stopped goes on with what is missing", async ({ page, email }) => {
  await openRun(page, email);
  await openTab(page, "files");
  const sent = [];
  const arrived = [];
  page.on("request", (request) => {
    const part = /\/parts\/(\d+)$/.exec(request.url());
    if (part) sent.push(part[1]);
  });
  page.on("response", (response) => {
    const part = /\/parts\/(\d+)$/.exec(response.url());
    if (part) arrived.push(part[1]);
  });
  await page.route("**/parts/2", (route) => route.abort());
  await choose(page, big("big.jtl"));
  await expect
    .poll(() => arrived.toSorted((a, b) => a - b), { timeout: 20_000 })
    .toEqual(["1", "3"]);
  await expect(page.getByRole("progressbar")).toBeVisible();

  page.on("dialog", (dialog) => void dialog.accept());
  await page.reload();
  await openTab(page, "files");
  await expect(rowOf(page, "big.jtl")).toContainText(text.files.half);
  await expect(
    rowOf(page, "big.jtl").getByRole("button", { name: text.files.leaveOut }),
  ).toBeVisible();
  await expectAccessible(page);
  await page.unroute("**/parts/2");
  sent.length = 0;
  await choose(page, big("big.jtl"));
  await expect(rowOf(page, "big.jtl")).toContainText("480,000 requests.", { timeout: 60_000 });
  expect(sent).toEqual(["2"]);
});

test("a login that expires during the upload doesn't stop it", async ({ page, email, context }) => {
  await openRun(page, email);
  await openTab(page, "files");
  let renewed = 0;
  page.on("request", (request) => {
    if (request.url().endsWith("/api/auth/refresh")) renewed += 1;
  });
  // The file is announced, and then the browser throws the token away, as it does after 10 minutes.
  await page.route("**/api/runs/*/files", async (route) => {
    const response = await route.fetch();
    await context.clearCookies({ name: "redthread_access" });
    await route.fulfill({ response });
  });
  // The page would ask for the run in between, and renew it then.
  for (const asked of ["**/api/runs/*", "**/api/runs/*/analysis"]) {
    // oxlint-disable-next-line no-await-in-loop -- one after the other is enough
    await page.route(asked, (route) => (renewed > 0 ? route.continue() : route.abort()));
  }
  // Two whole parts and a bit. A server refuses a big part before it has read all of it.
  await choose(page, big("long.jtl"));
  await expect(rowOf(page, "long.jtl")).toContainText("480,000 requests.", { timeout: 60_000 });
  expect(renewed).toBe(1);
});

test("a person says which script the test ran", async ({ page, email }) => {
  await openRun(page, email);
  await openTab(page, "files");
  let isHeld = true;
  await page.route("**/api/runs/*", async (route) => {
    const response = await route.fetch();
    const json = await response.json();
    if (isHeld && json.script) json.script = { state: "waiting", refusal: null };
    await route.fulfill({ response, json });
  });
  await choose(page, sample("structure.jmx"), sample("dependencies.jmx"));
  const notice = page.getByText(text.script.chooseMain);
  for (const name of ["structure.jmx", "dependencies.jmx"]) {
    // oxlint-disable-next-line no-await-in-loop -- one after the other is enough
    await expect(rowOf(page, name)).toContainText("elements.", { timeout: 20_000 });
  }
  // Both are read, and the page goes on asking until they are put together.
  isHeld = false;
  await expect(notice).toBeVisible({ timeout: 20_000 });
  await expectAccessible(page);
  await page.getByRole("button", { name: /^structure\.jmx, \d+ kB$/ }).click();
  await expect(notice).toBeHidden({ timeout: 20_000 });
  const [one, other] = [rowOf(page, "structure.jmx"), rowOf(page, "dependencies.jmx")];
  await expect(one).toContainText(text.files.main);
  await other.getByRole("button", { name: text.files.makeMain }).click();
  await expect(other).toContainText(text.files.main);
  await expect(one).not.toContainText(text.files.main);
});

test("a reload during the reading shows how far it is", async ({ page, email }) => {
  await openRun(page, email);
  await openTab(page, "files");
  // A file this small is read at once, so the server's answer is held back halfway.
  await page.route("**/api/runs/*", async (route) => {
    const response = await route.fetch();
    const found = await response.json();
    for (const file of found.files) {
      if (file.state !== "uploading") {
        Object.assign(file, { state: "reading", bytes_read: file.size / 2, outcome: null });
      }
    }
    await route.fulfill({ response, json: found });
  });
  await choose(page, jtl("half.jtl", ["1772528400000,12,Pay,Buyers 1-1,true"]));
  const progress = page.getByRole("progressbar", { name: text.files.reading });
  await expect(progress).toHaveAttribute("aria-valuenow", "50");
  await page.reload();
  await openTab(page, "files");
  await expect(progress).toHaveAttribute("aria-valuenow", "50");
  await expectAccessible(page);
  await page.unroute("**/api/runs/*");
  // The page asks again by itself.
  await expect(rowOf(page, "half.jtl")).toContainText("1 request.");
});

test("what was typed before the first file stays", async ({ page, email }) => {
  await openRun(page, email);
  await openTab(page, "files");
  await page.getByLabel(text.runs.name).fill("Before the index");
  await button(page, text.runs.kinds.load).click();
  await choose(page, jtl("stress.jtl", ["1772528400000,12,Pay,Buyers 1-1,true"]));
  await expect(rowOf(page, "stress.jtl")).toContainText("1 request.", { timeout: 20_000 });
  await expect(page.getByLabel(text.runs.name)).toHaveValue("Before the index");
  await expect(button(page, text.runs.kinds.load)).toHaveAttribute("aria-pressed", "true");
});
