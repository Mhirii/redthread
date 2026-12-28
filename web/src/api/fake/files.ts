/* Made-up files, and what a drawing reads from them. The server does this for real files later. */
import type { DrawingKind } from "../../generated/board/DrawingKind";
import type { Lines } from "../../generated/board/Lines";
import type { Source } from "../../generated/board/Source";
import type { Drawing, Reading } from "../evidence";

const MINUTE = 60_000;

export type Curve = {
  shape: "jump" | "climb" | "saw" | "flat";
  most: number;
  limit: number | null;
  to: number;
  unit: string;
};

/** The same numbers for the same name. */
function random(seed: string) {
  let state = 7;
  for (const letter of seed)
    state = Math.trunc((state * 31 + (letter.codePointAt(0) ?? 0)) % 2 ** 31);
  return () => {
    state = (state * 1_103_515_245 + 12_345) % 2 ** 31;
    return state / 2 ** 31;
  };
}

function heightAt(shape: Curve["shape"], x: number, noise: number): number {
  switch (shape) {
    case "jump":
      return x < 0.5 ? 0.16 + 0.12 * x + Math.max(0, x - 0.32) * 2.45 + noise : 1;
    case "climb":
      return 0.1 + 0.9 * Math.min(1, x ** 0.8) + noise * 0.6;
    case "saw":
      return 0.55 + 0.45 * ((x * 7) % 1) + noise;
    default:
      return 0.94 + noise * 2;
  }
}

/** Twenty minutes of measurements, one line each. */
export function curveFile(name: string, { shape, limit, to, unit }: Curve, start: number): string {
  const next = random(name);
  const steps = 40;
  const lines = Array.from({ length: steps + 1 }, (_, step) => {
    const height = Math.min(1, heightAt(shape, step / steps, (next() - 0.5) * 0.05));
    const at = new Date(start + (step * 20 * MINUTE) / steps).toISOString();
    return [at, (height * to).toFixed(2), limit ?? ""].join(",");
  });
  return [`time,${unit.trim()},limit`, ...lines].join("\n");
}

/** Something to look at for evidence whose file nobody wrote. */
export function sampleFile(kind: DrawingKind, name: string, start: number): string {
  const next = random(name);
  const some = (most: number) => Math.round(next() * most);
  switch (kind) {
    case "curve":
      return curveFile(
        name,
        { shape: "jump", most: 100, limit: 80, to: 60 + some(40), unit: "%" },
        start,
      );
    case "log":
      return [
        "14:32:58 200 connections in use",
        "14:33:01 waiting for a connection",
        "14:33:06 timeout after 5,000 ms",
        "14:33:07 timeout after 5,000 ms",
        "14:33:12 pool is full",
      ].join("\n");
    case "code":
      return [" pool:", "+  size: 20", "   timeout: 5s"].join("\n");
    case "trace":
      return [
        "step,start_ms,length_ms",
        `request,0,${3000 + some(900)}`,
        `get connection,20,${1500 + some(400)}`,
        `SELECT,${2000 + some(100)},${700 + some(200)}`,
      ].join("\n");
    case "values":
      return [`Average: ${1 + some(4)}.${some(9)} s`, `Waiting: ${some(400)}`, "Errors: 0"].join(
        "\n",
      );
    case "bars":
      return [
        "name,s",
        `Before,${(0.5 + next()).toFixed(1)}`,
        `After,${(2 + next() * 2).toFixed(1)}`,
      ].join("\n");
    case "heat": {
      const columns = Array.from({ length: 12 }, (_, index) => `${(index + 1) * 100} users`);
      const rows = ["over 4 s", "3 s", "2 s", "1 s", "under 1 s"].map((row, above) =>
        [row, ...columns.map((_, index) => Math.max(0, (index - 3 - above) * 12 + some(20)))].join(
          ",",
        ),
      );
      return [["", ...columns].join(","), ...rows].join("\n");
    }
    default:
      return [
        "Sort | 12 rows",
        "  Index scan | customers, 1 row",
        "  Full scan | orders, 4.1 M rows",
      ].join("\n");
  }
}

type Line = { words: string; red: boolean };

const within = (number: number, ranges: readonly Lines[]) =>
  ranges.some(({ first, last }) => number >= first && number <= last);

function drawingOf(kind: DrawingKind, lines: Line[]): Drawing {
  // The first line of a table names its columns.
  const [head] = lines;
  const cells = lines.slice(1).map(({ words, red }) => ({ cells: words.split(","), red }));
  const unit = head?.words.split(",")[1] ?? "";
  switch (kind) {
    case "curve": {
      const points = cells.map(({ cells: [at = "", value] }): [number, number] => [
        Date.parse(at),
        Number(value),
      ]);
      const limit = cells[0]?.cells[2];
      return { kind, points, limit: limit ? Number(limit) : null, unit };
    }
    case "log":
      return {
        kind,
        lines: lines.map(({ words, red }) => {
          const [at = "", ...rest] = words.split(" ");
          return /^\d\d:\d\d/.test(at)
            ? { at, words: rest.join(" "), red }
            : { at: "", words, red };
        }),
      };
    case "code":
      return {
        kind,
        lines: lines.map(({ words, red }) => ({
          added: words.startsWith("+"),
          words: words.slice(1).trim(),
          red,
        })),
      };
    case "trace":
      return {
        kind,
        steps: cells.map(({ cells: [name = "", start, length], red }) => ({
          name,
          start: Number(start),
          length: Number(length),
          red,
        })),
      };
    case "values":
      return {
        kind,
        rows: lines.map(({ words, red }) => {
          const [name = "", value = ""] = words.split(": ");
          return { name, value, red };
        }),
      };
    case "bars":
      return {
        kind,
        unit,
        bars: cells.map(({ cells: [name = "", value], red }) => ({
          name,
          value: Number(value),
          red,
        })),
      };
    case "heat":
      return {
        kind,
        columns: head?.words.split(",").slice(1) ?? [],
        rows: cells.map(({ cells: [name = "", ...values] }) => ({
          name,
          shares: values.map((value) => Math.min(1, Number(value) / 100)),
        })),
      };
    default:
      return {
        kind: "plan",
        steps: lines.map(({ words, red }) => {
          const [name = "", what = ""] = words.split("|");
          return {
            depth: (words.length - words.trimStart().length) / 2,
            name: name.trim(),
            what: what.trim(),
            red,
          };
        }),
      };
  }
}

/** Their first line names the columns, so it is always read. */
const TABLES: ReadonlySet<DrawingKind> = new Set(["curve", "trace", "bars", "heat"]);

/** Reads only what the source points at. */
export function readDrawing(kind: DrawingKind, source: Source, file: string | undefined): Reading {
  if (source.type !== "file" || file === undefined) return { type: "missing" };
  const all = file.split("\n");
  const { lines: ranges, highlight } = source;
  // Every range has to be there, or the drawing would leave something out without saying it.
  if (ranges.some(({ last }) => last > all.length)) return { type: "missing" };
  const picked = all.flatMap((words, index) =>
    ranges.length === 0 || within(index + 1, ranges)
      ? [{ words, red: within(index + 1, highlight) }]
      : [],
  );
  const named = TABLES.has(kind) && ranges.length > 0 && !within(1, ranges);
  const names = named ? [{ words: all[0] ?? "", red: false }] : [];
  return { type: "drawing", drawing: drawingOf(kind, [...names, ...picked]) };
}
