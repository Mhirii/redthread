/* Every sentence people see is in en.json. The server reads that file too, to check the lines an
   operator replaces, and sends those along in index.html. */
import type { Failure } from "../api/client";
import type { Refusal } from "../generated/reading/Refusal";
import type { ReadSla } from "../generated/ReadSla";
import type { SessionKind } from "../generated/SessionKind";
import type { SessionState } from "../generated/SessionState";
import english from "./en.json" with { type: "json" };

/** How dates and numbers are written. It isn't a sentence, so it can't be replaced. */
export const LOCALE = "en";

type Lines = { [name: string]: string | Lines };

/** Puts the replaced lines in the place of the original ones. Their names look like `login.title`. */
export function replaceLines(lines: Lines, replaced: Record<string, string>) {
  for (const [name, line] of Object.entries(replaced)) {
    const path = name.split(".");
    const last = path.pop() ?? "";
    let group: string | Lines | undefined = lines;
    for (const step of path) group = typeof group === "object" ? group[step] : undefined;
    // The server only sends names that exist.
    if (typeof group === "object" && typeof group[last] === "string") group[last] = line;
  }
}

export const text = structuredClone(english) satisfies {
  errors: Record<Failure, string>;
  refusals: Record<Refusal["code"], string>;
  results: { sla: { refused: Record<Exclude<ReadSla["code"], "read">, string> } };
  sessions: { kinds: Record<SessionKind, string>; states: Record<SessionState, string> };
};

// The tests read this file too, and have no document.
if (typeof document !== "undefined") {
  const sent = document.querySelector<HTMLMetaElement>('meta[name="replaced-text"]');
  if (sent) replaceLines(text, JSON.parse(sent.content));
}

/** Fills in the words in {braces}. */
export function fill(line: string, values: Record<string, string>): string {
  return line.replaceAll(/\{(\w+)\}/g, (whole, name: string) =>
    Object.hasOwn(values, name) ? (values[name] ?? whole) : whole,
  );
}
