/* What a piece of evidence shows. The server reads every value from the file. An AI only names the
   lines, so a drawing can't show something the file doesn't say. */

/** `red` is what the evidence is about. */
export type Drawing =
  | {
      kind: "curve";
      /** When, in milliseconds, and how much. */
      points: [number, number][];
      limit: number | null;
      unit: string;
    }
  | { kind: "log"; lines: { at: string; words: string; red: boolean }[] }
  | { kind: "code"; lines: { added: boolean; words: string; red: boolean }[] }
  | { kind: "trace"; steps: { name: string; start: number; length: number; red: boolean }[] }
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
  /** A screenshot, as it is. */
  | { type: "picture"; src: string }
  | { type: "text"; text: string }
  /** The file doesn't have what the evidence points at. */
  | { type: "missing" };
