/* What a piece of evidence shows. The server reads every value from the file. An AI only names the
   lines, so a drawing can't show something the file doesn't say. */

import type { Millis } from "../generated/board/Millis";
import type { Timestamp } from "../generated/board/Timestamp";

/** `red` is what the evidence is about. */
export type Drawing =
  | {
      kind: "curve";
      /** When, and how much. */
      points: [Timestamp, number][];
      limit: number | null;
      unit: string;
    }
  | { kind: "log"; lines: { at: string; words: string; red: boolean }[] }
  | { kind: "code"; lines: { added: boolean; words: string; red: boolean }[] }
  | { kind: "trace"; steps: { name: string; start: Millis; length: Millis; red: boolean }[] }
  | { kind: "values"; rows: { name: string; value: string; red: boolean }[] }
  | { kind: "bars"; bars: { name: string; value: number; red: boolean }[]; unit: string }
  | {
      kind: "heat";
      columns: string[];
      /** From 0 to 1, for each column. */
      rows: { name: string; shares: number[] }[];
    }
  | { kind: "plan"; steps: { depth: number; name: string; what: string; red: boolean }[] };

export type Reading =
  | { type: "drawing"; drawing: Drawing }
  /** A screenshot, as it is. The demo has some that come from the server by their address. */
  | { type: "picture"; src: string | Blob }
  | { type: "text"; text: string }
  /** The file doesn't have what the evidence points at. */
  | { type: "missing" };

/** As the server says it. A picture is fetched on its own. */
export type ServerReading =
  | Exclude<Reading, { type: "picture" }>
  | { type: "picture"; file: string };
