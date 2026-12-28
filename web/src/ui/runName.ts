import type { Run } from "../generated/Run";
import { fill, text } from "../text/en";
import { when } from "../text/when";

/** A run without a name is called by its number. */
export const runName = ({ name, number }: Pick<Run, "name" | "number">) =>
  name ?? fill(text.runs.unnamed, { number: String(number) });

/** The line under its name. The number is only in it when the name says something else. */
export function aboutRun({ name, number, kind, created_at }: Run): string {
  const parts = [];
  if (name) parts.push(runName({ name: null, number }));
  if (kind) parts.push(text.runs.kinds[kind]);
  const made = fill(text.runs.made, { created: when(created_at) });
  return parts.length > 0 ? `${parts.join(", ")}. ${made}` : made;
}
