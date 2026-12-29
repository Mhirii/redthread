import { expect, test } from "vitest";

import { nameWithKind, unzip } from "./zipped";

type Inside = { name: string; content: string; stored?: boolean; locked?: boolean; big?: boolean };

const bytesOf = (text: string) => new TextEncoder().encode(text);

async function through(
  data: BlobPart,
  change: ReadableWritablePair<Uint8Array<ArrayBuffer>, BufferSource>,
) {
  const changed = new Blob([data]).stream().pipeThrough(change);
  return new Uint8Array(await new Response(changed).arrayBuffer());
}

function crcOf(data: Uint8Array): number {
  let crc = 0xff_ff_ff_ff;
  for (const byte of data) {
    crc ^= byte;
    for (let bit = 0; bit < 8; bit += 1) crc = (crc >>> 1) ^ (crc & 1 ? 0xed_b8_83_20 : 0);
  }
  return ~crc >>> 0;
}

/** Numbers of 2, 4 or 8 bytes after each other. */
function numbers(...all: readonly (readonly [size: 2 | 4 | 8, value: number])[]) {
  const view = new DataView(new ArrayBuffer(all.reduce((sum, [size]) => sum + size, 0)));
  let at = 0;
  for (const [size, value] of all) {
    if (size === 2) view.setUint16(at, value, true);
    else if (size === 4) view.setUint32(at, value, true);
    else view.setBigUint64(at, BigInt(value), true);
    at += size;
  }
  return view.buffer;
}

/** A ZIP as other programs write it. A big one says its sizes in 8 bytes. */
async function zipOf(name: string, inside: readonly Inside[]): Promise<File> {
  const files: Blob[] = [];
  const list: Blob[] = [];
  let start = 0;
  for (const { name: called, content, stored = false, locked = false, big = false } of inside) {
    const plain = bytesOf(content);
    // oxlint-disable-next-line no-await-in-loop -- each one starts where the one before ends
    const data = stored ? plain : await through(plain, new CompressionStream("deflate-raw"));
    const title = bytesOf(called);
    const size = (length: number) => [4, big ? 0xff_ff_ff_ff : length] as const;
    const extra = big
      ? numbers([2, 1], [2, 16], [8, plain.length], [8, data.length])
      : new ArrayBuffer(0);
    const about = (more: number) =>
      numbers(
        [2, 20],
        [2, locked ? 1 : 0],
        [2, stored ? 0 : 8],
        [4, 0],
        [4, crcOf(plain)],
        size(data.length),
        size(plain.length),
        [2, title.length],
        [2, more],
      );
    const file = new Blob([numbers([4, 0x04_03_4b_50]), about(0), title, data]);
    const place = numbers([2, 0], [2, 0], [2, 0], [4, 0], [4, start]);
    const made = numbers([4, 0x02_01_4b_50], [2, 20]);
    list.push(new Blob([made, about(extra.byteLength), place, title, extra]));
    files.push(file);
    start += file.size;
  }
  const all = new Blob(list);
  const end = numbers([4, 0x06_05_4b_50], [4, 0], [4, 0], [4, all.size], [4, start], [2, 0]);
  return new File([...files, all, end], name);
}

const RESULTS = "timeStamp,elapsed,label,success\n1772528400000,12,Pay,true\n";

async function contentsOf(files: readonly File[]) {
  const read = files.map(async (file) => {
    if (!file.name.endsWith(".gz")) return [file.name, await file.text()] as const;
    // It refuses a wrong size or a wrong check at the end.
    const content = await through(file, new DecompressionStream("gzip"));
    return [file.name, new TextDecoder().decode(content)] as const;
  });
  return Object.fromEntries(await Promise.all(read));
}

test("each file of a ZIP comes out as it went in, also from a folder", async () => {
  const found = await unzip(
    await zipOf("run.zip", [
      { name: "out/", content: "", stored: true },
      { name: "out/results.jtl", content: RESULTS },
      { name: "out/plan.jmx", content: "<jmeterTestPlan/>", stored: true },
      { name: "out/jmeter.log", content: "a log", big: true },
      { name: "__MACOSX/out/._results.jtl", content: "hidden" },
      { name: "out/report/index.html", content: "<html/>" },
      { name: "out/older.zip", content: "a ZIP in a ZIP" },
    ]),
  );
  expect(await contentsOf(found?.files ?? [])).toEqual({
    "results.jtl.gz": RESULTS,
    "plan.jmx": "<jmeterTestPlan/>",
    "jmeter.log.gz": "a log",
  });
  expect(found?.leftOut).toEqual(["out/report/index.html", "out/older.zip"]);
  expect(found?.isLocked).toBe(false);
});

test("one file next to a hidden one of macOS comes out too", async () => {
  const inside = [
    { name: "out/.DS_Store", content: "hidden" },
    { name: "out/results.jtl", content: RESULTS },
  ];
  const found = await unzip(await zipOf("run.zip", inside));
  expect(await contentsOf(found?.files ?? [])).toEqual({ "results.jtl.gz": RESULTS });
  expect(found?.leftOut).toEqual([]);
});

/** A file with 4 GB more of nothing in it, which are only there when they are asked for. */
class Far extends File {
  static readonly gap = 2 ** 32;
  readonly #at: number;
  readonly #all: File;

  constructor(all: File, at: number) {
    super([], all.name);
    this.#all = all;
    this.#at = at;
  }

  override get size() {
    return this.#all.size + Far.gap;
  }

  override slice(from = 0, to = this.size): Blob {
    const start = from < 0 ? this.size + from : from;
    const before = this.#all.slice(start, Math.max(start, Math.min(to, this.#at)));
    const after = this.#at + Far.gap;
    const rest = this.#all.slice(
      Math.max(start, after) - Far.gap,
      Math.max(to, after, start) - Far.gap,
    );
    const nothing = Math.max(0, Math.min(to, after) - Math.max(start, this.#at));
    // Nobody reads a whole file here.
    const between = new Uint8Array(nothing > 1_000_000 ? 0 : nothing);
    return new Blob([start < this.#at ? before : "", between, rest]);
  }
}

test("a ZIP of macOS with more than 4 GB still says where its files are", async () => {
  const big = { name: "big.jtl", content: RESULTS, stored: true };
  const small = { name: "plan.jmx", content: "<jmeterTestPlan/>" };
  const all = await zipOf("run.zip", [big, small, { ...small, name: "other.jmx" }]);
  const end = 30 + big.name.length + RESULTS.length;
  const found = await unzip(new Far(all, end));
  expect(found?.files.map(({ name }) => name)).toEqual(["big.jtl", "plan.jmx.gz", "other.jmx.gz"]);
  expect(await contentsOf(found?.files.slice(1) ?? [])).toEqual({
    "plan.jmx.gz": small.content,
    "other.jmx.gz": small.content,
  });
});

test("results named .csv are results, and other .csv files are metrics", async () => {
  const cpu = "time,cpu\n10:00,40\n";
  const inside = [
    { name: "results.csv", content: RESULTS },
    { name: "cpu.csv", content: cpu },
  ];
  const found = await unzip(await zipOf("run.zip", inside));
  expect(await contentsOf(found?.files ?? [])).toEqual({
    "results.jtl.gz": RESULTS,
    "cpu.csv.gz": cpu,
  });
  const alone = await zipOf("results.zip", inside.slice(0, 1));
  expect(await unzip(alone)).toBeNull();
  expect(await nameWithKind(alone)).toBe("results.jtl.zip");
});

test("results with the same name keep their folder", async () => {
  const inside = ["a", "b"].map((name) => ({ name: `${name}/results.jtl`, content: RESULTS }));
  const found = await unzip(await zipOf("run.zip", inside));
  expect(found?.files.map(({ name }) => name)).toEqual(["a/results.jtl.gz", "b/results.jtl.gz"]);
});

test("a ZIP with a password says so, and what isn't a ZIP is left to the server", async () => {
  const inside = [
    { name: "results.jtl", content: RESULTS, locked: true },
    { name: "plan.jmx", content: "<jmeterTestPlan/>", locked: true },
  ];
  expect(await unzip(await zipOf("run.zip", inside))).toEqual({
    files: [],
    leftOut: [],
    isLocked: true,
  });
  expect(await unzip(new File(["nothing"], "run.zip"))).toBeNull();
  expect(await unzip(new File([RESULTS], "results.jtl"))).toBeNull();
});
