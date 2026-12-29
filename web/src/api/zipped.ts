/* What lies in a .zip, from the list at its end, so that nothing has to be unpacked. */

const LIST_ENDS = 0x06_05_4b_50;
const ENTRY = 0x02_01_4b_50;
/** Without the comment that can follow it, which has up to 65,535 bytes. */
const END_SIZE = 22;
const ENTRY_SIZE = 46;
/** Longer ones hold more than the one file that a run takes. */
const MOST = 1_000_000;

const viewOf = async (part: Blob) => new DataView(await part.arrayBuffer());

/** The names of the files in it. None when it can't be read. */
async function namesIn(data: Blob): Promise<string[]> {
  const tail = await viewOf(data.slice(-(END_SIZE + 0xff_ff)));
  let end = tail.byteLength - END_SIZE;
  while (end >= 0 && tail.getUint32(end, true) !== LIST_ENDS) end -= 1;
  if (end < 0) return [];
  const [size, start] = [tail.getUint32(end + 12, true), tail.getUint32(end + 16, true)];
  if (size > MOST) return [];
  const list = await viewOf(data.slice(start, start + size));
  const names: string[] = [];
  let at = 0;
  while (at + ENTRY_SIZE <= list.byteLength && list.getUint32(at, true) === ENTRY) {
    const length = list.getUint16(at + 28, true);
    const name = new Uint8Array(list.buffer, at + ENTRY_SIZE).subarray(0, length);
    names.push(new TextDecoder().decode(name));
    at += ENTRY_SIZE + length + list.getUint16(at + 30, true) + list.getUint16(at + 32, true);
  }
  // macOS adds a folder with a hidden companion for each file.
  return names.filter((name) => !name.endsWith("/") && !name.startsWith("__MACOSX/"));
}

/** The name that says what a file holds: `results.zip` with a JTL in it is `results.jtl.zip`. */
export async function nameWithKind(file: File): Promise<string> {
  const [, plain] = /^(.*)\.zip$/iu.exec(file.name) ?? [];
  if (plain === undefined || /\.(jtl|jmx|log|csv)$/iu.test(plain)) return file.name;
  const names = await namesIn(file).catch(() => []);
  const kind = names.length === 1 ? /\.(jtl|jmx|log|csv)$/iu.exec(names[0] ?? "")?.[0] : undefined;
  return kind ? `${plain}${kind.toLowerCase()}.zip` : file.name;
}
