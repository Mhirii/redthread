/* A file from this computer, before it is on the board: what it shows, and what its name says. */
import type { Reading } from "../api/evidence";
import type { EvidenceContent } from "../generated/board/EvidenceContent";
import type { ObservedTime } from "../generated/board/ObservedTime";

const PICTURE = /^image\/(png|jpeg|gif|webp|avif|bmp)$/;
/** What the server takes. */
const REAL_PICTURE = /^image\/(png|jpeg|webp)$/;
const REAL_BYTES = 10 * 1024 * 1024;
const WORDS = /\.(log|txt|csv|json|ya?ml|md|out)$/i;
const RUN = /\.(jtl|jmx)$/i;
/** Enough to see what it is. The server reads the rest. */
const MOST_BYTES = 65_536;
const MOST_LINES = 200;
const MINUTE = 60_000;

/** Such as "Screenshot 2026-09-21 at 16.42.10.png". */
const STAMP = /(\d{4})[-_.]?(\d\d)[-_.]?(\d\d)\D{1,6}(\d{1,2})[.:_h-](\d\d)/;

export function timeInName(name: string): ObservedTime | null {
  const found = STAMP.exec(name);
  if (!found) return null;
  const [year = 0, month = 0, day = 0, hour = 0, minute = 0] = found.slice(1).map(Number);
  const real = month >= 1 && month <= 12 && day >= 1 && day <= 31 && hour < 24 && minute < 60;
  if (!real) return null;
  const start = new Date(year, month - 1, day, hour, minute).getTime();
  return { window: { start, end: start + MINUTE }, source: "file_name" };
}

export type NewFile = {
  file: File;
  name: string;
  reading: Reading;
  time: ObservedTime | null;
  /** What the evidence points at, once the server has the file. */
  shows: (id: string) => EvidenceContent;
};

/** `run` is a file of a test, which belongs in a run of its own. */
export type Refused = { refused: "run" | "unreadable" | "noPicture" | "tooBig"; name: string };

export async function readNewFile(
  file: File,
  pasted: string,
  /** The AI can read it. Otherwise only a picture can be added. */
  fills: boolean,
): Promise<NewFile | Refused> {
  // What is pasted is always called the same.
  const name = !file.name || file.name === "image.png" ? pasted : file.name;
  const base = { file, name, time: timeInName(file.name) };
  if (RUN.test(name)) return { refused: "run", name };
  if (!fills && !REAL_PICTURE.test(file.type)) return { refused: "noPicture", name };
  if (!fills && file.size > REAL_BYTES) return { refused: "tooBig", name };
  if (PICTURE.test(file.type)) {
    return {
      ...base,
      reading: { type: "picture", src: file },
      shows: (id) => ({ type: "file", file: id }),
    };
  }
  if (!WORDS.test(name)) return { refused: "unreadable", name };
  const start = await file.slice(0, MOST_BYTES).text();
  const lines = start.trimEnd().split(/\r?\n/).slice(0, MOST_LINES);
  return {
    ...base,
    reading: {
      type: "drawing",
      drawing: {
        kind: "log",
        lines: lines.map((line) => {
          const [, at = "", words = line] = /^(\d\d:\d\d(?::\d\d)?)\S*\s+(.*)$/.exec(line) ?? [];
          return { at, words, red: false };
        }),
      },
    },
    shows: (id) => ({
      type: "drawing",
      kind: "log",
      source: {
        type: "file",
        file: id,
        lines: [{ first: 1, last: lines.length }],
        columns: [],
        window: null,
        highlight: [],
      },
    }),
  };
}
