/* What lies in a .zip, from the list at its end, so that nothing has to be unpacked. */

const LIST_ENDS = 0x06_05_4b_50;
const BIG_LIST_ENDS = 0x06_06_4b_50;
const ENTRY = 0x02_01_4b_50;
const FILE = 0x04_03_4b_50;
/** Without the comment that can follow it, which has up to 65,535 bytes. */
const END_SIZE = 22;
/** Before the end of a ZIP with more than 4 GB: where its own list ends. */
const LOCATOR_SIZE = 20;
const ENTRY_SIZE = 46;
/** Before the data of a file, without its name and what else comes with it. */
const HEADER_SIZE = 30;
/** A list with more names is no test. */
const MOST = 10_000_000;
/** A number that didn't fit, and is written again in more bytes. */
const ELSEWHERE = 0xff_ff_ff_ff;
/** What a number of 4 bytes starts again after. */
const FULL = 2 ** 32;
const BIG_NUMBERS = 1;
const STORED = 0;
const DEFLATED = 8;

type Entry = {
  name: string;
  isLocked: boolean;
  method: number;
  /** Of what is in it. */
  crc: number;
  packed: number;
  size: number;
  /** Where it starts in the ZIP. */
  start: number;
};

const viewOf = async (part: Blob) => new DataView(await part.arrayBuffer());
const long = (view: DataView, at: number) => Number(view.getBigUint64(at, true));

/** The numbers that need more than 4 bytes, in the order of the entry. */
function bigNumbers(list: DataView, from: number, to: number): number[] {
  for (let at = from; at + 4 <= to; at += 4 + list.getUint16(at + 2, true)) {
    if (list.getUint16(at, true) !== BIG_NUMBERS) continue;
    const count = Math.floor(list.getUint16(at + 2, true) / 8);
    return Array.from({ length: count }, (_, index) => long(list, at + 4 + index * 8));
  }
  return [];
}

function entryAt(list: DataView, at: number): Entry & { next: number } {
  const [length, more] = [list.getUint16(at + 28, true), list.getUint16(at + 30, true)];
  const name = new Uint8Array(list.buffer, at + ENTRY_SIZE).subarray(0, length);
  const extra = at + ENTRY_SIZE + length;
  const big = bigNumbers(list, extra, extra + more);
  const number = (from: number) => {
    const short = list.getUint32(from, true);
    return short === ELSEWHERE ? (big.shift() ?? short) : short;
  };
  const [size, packed, start] = [number(at + 24), number(at + 20), number(at + 42)];
  return {
    name: new TextDecoder().decode(name),
    isLocked: (list.getUint16(at + 8, true) & 1) === 1,
    method: list.getUint16(at + 10, true),
    crc: list.getUint32(at + 16, true),
    packed,
    size,
    start,
    next: extra + more + list.getUint16(at + 32, true),
  };
}

/** macOS cuts the numbers of a ZIP with more than 4 GB instead of writing them in more bytes. So
 *  each file is looked for after the one before it. */
async function uncut(data: Blob, entries: readonly Entry[], end: number): Promise<Entry[]> {
  const starts: number[] = [];
  let from = 0;
  for (const { start, packed } of entries) {
    let at = start;
    // oxlint-disable-next-line no-await-in-loop -- each one is after the one before
    while (at < end && (at < from || !(await isFile(data, at)))) at += FULL;
    starts.push(at);
    from = at + packed;
  }
  return entries.map((entry, index) => {
    const start = starts[index] ?? entry.start;
    const room = (starts[index + 1] ?? end) - start - entry.packed;
    return { ...entry, start, packed: entry.packed + Math.max(0, Math.floor(room / FULL)) * FULL };
  });
}

async function isFile(data: Blob, at: number): Promise<boolean> {
  const start = await viewOf(data.slice(at, at + 4));
  return start.byteLength === 4 && start.getUint32(0, true) === FILE;
}

/** The files in it, also hidden ones. `null` when it can't be read. */
async function entriesIn(data: Blob): Promise<Entry[] | null> {
  const tail = await viewOf(data.slice(-(LOCATOR_SIZE + END_SIZE + 0xff_ff)));
  let end = tail.byteLength - END_SIZE;
  while (end >= 0 && tail.getUint32(end, true) !== LIST_ENDS) end -= 1;
  if (end < 0) return null;
  let [size, start] = [tail.getUint32(end + 12, true), tail.getUint32(end + 16, true)];
  const listStart = data.size - tail.byteLength + end - size;
  const isCut = start !== ELSEWHERE && listStart - start >= FULL;
  if (isCut) start = listStart;
  if ((size === ELSEWHERE || start === ELSEWHERE) && end >= LOCATOR_SIZE) {
    const at = long(tail, end - LOCATOR_SIZE + 8);
    const own = await viewOf(data.slice(at, at + 56));
    if (own.byteLength < 56 || own.getUint32(0, true) !== BIG_LIST_ENDS) return null;
    [size, start] = [long(own, 40), long(own, 48)];
  }
  if (size > MOST) return null;
  const list = await viewOf(data.slice(start, start + size));
  const entries: Entry[] = [];
  let at = 0;
  while (at + ENTRY_SIZE <= list.byteLength && list.getUint32(at, true) === ENTRY) {
    const { next, ...entry } = entryAt(list, at);
    entries.push(entry);
    at = next;
  }
  const whole = isCut ? await uncut(data, entries, start) : entries;
  // macOS adds a folder with a hidden companion for each file. The server doesn't count it either.
  return whole.filter(({ name }) => !/(^__MACOSX\/|\/$)/u.test(name));
}

const isHidden = ({ name }: Entry) => /(^|\/)\.[^/]*$/u.test(name);

const KIND = /\.(jtl|jmx|log|csv)$/iu;
const kindOf = (name: string) => KIND.exec(name)?.[0].toLowerCase();
const canOpen = ({ isLocked, method }: Entry) =>
  !isLocked && (method === STORED || method === DEFLATED);

/** Its bytes as they are in the ZIP. */
async function bytesOf(data: Blob, { start, packed }: Entry): Promise<Blob> {
  const header = await viewOf(data.slice(start, start + HEADER_SIZE));
  const from = start + HEADER_SIZE + header.getUint16(26, true) + header.getUint16(28, true);
  return data.slice(from, from + packed);
}

/** JMeter also writes its results as .csv, and then the first line names these columns. */
async function isResults(data: Blob, entry: Entry): Promise<boolean> {
  if (kindOf(entry.name) !== ".csv" || !canOpen(entry)) return false;
  const bytes = (await bytesOf(data, entry)).stream();
  const plain =
    entry.method === STORED ? bytes : bytes.pipeThrough(new DecompressionStream("deflate-raw"));
  const reader = plain.getReader();
  const { value } = await reader.read();
  void reader.cancel().catch(() => {
    // Nobody needs the rest.
  });
  const [first = ""] = new TextDecoder().decode(value).split("\n", 1);
  return /\btimeStamp\b/u.test(first) && /\belapsed\b/u.test(first);
}

/** The name that says what a file holds: `results.zip` with a JTL in it is `results.jtl.zip`. */
export async function nameWithKind(file: File): Promise<string> {
  const [, plain] = /^(.*)\.zip$/iu.exec(file.name) ?? [];
  if (plain === undefined || KIND.test(plain)) return file.name;
  const [entry, ...others] = (await entriesIn(file).catch(() => null)) ?? [];
  if (!entry || others.length > 0) return file.name;
  const kind = (await isResults(file, entry).catch(() => false)) ? ".jtl" : kindOf(entry.name);
  return kind ? `${plain}${kind}.zip` : file.name;
}

/** A .gz is these bytes with a short header, and how to check them at the end. */
function asGzip(bytes: Blob, { crc, size }: Entry, name: string): File {
  const header = new Uint8Array([0x1f, 0x8b, DEFLATED, 0, 0, 0, 0, 0, 0, 0xff]);
  const end = new DataView(new ArrayBuffer(8));
  end.setUint32(0, crc, true);
  end.setUint32(4, size % 2 ** 32, true);
  return new File([header, bytes, end.buffer], `${name}.gz`);
}

/** What was found in a ZIP with several files. */
export type Unzipped = {
  files: File[];
  /** Their names, because nothing here reads them. */
  leftOut: string[];
  /** It needs a password, or was packed in a way that nothing here opens. */
  isLocked: boolean;
};

const alone = (name: string) => name.replace(/^.*\//u, "");

/** Takes a ZIP with several files apart without unpacking any. `null` for everything else, also for
 *  a ZIP with one file, which the server opens itself. */
export async function unzip(data: File): Promise<Unzipped | null> {
  if (!/\.zip$/iu.test(data.name)) return null;
  const all = await entriesIn(data).catch(() => null);
  if (!all || all.length < 2) return null;
  const entries = all.filter((entry) => !isHidden(entry));
  const known = entries.filter(({ name }) => kindOf(name) !== undefined);
  const leftOut = entries.filter((entry) => !known.includes(entry)).map(({ name }) => name);
  const files = known.filter(canOpen).map(async (entry) => {
    const isTwice = known.filter(({ name }) => alone(name) === alone(entry.name)).length > 1;
    // The results of several load generators often have the same name, each in its own folder.
    const plain = isTwice ? entry.name : alone(entry.name);
    const name = (await isResults(data, entry)) ? plain.replace(KIND, ".jtl") : plain;
    const bytes = await bytesOf(data, entry);
    return entry.method === STORED ? new File([bytes], name) : asGzip(bytes, entry, name);
  });
  return { files: await Promise.all(files), leftOut, isLocked: !known.every(canOpen) };
}
