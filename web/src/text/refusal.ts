import type { RunFile } from "../generated/RunFile";
import type { Refusal } from "../generated/reading/Refusal";
import { fill, text } from "./en";
import { amount, size } from "./size";

/** What is wrong with a file, where, and what to do. */
export function whyRefused(refusal: Refusal, files: readonly RunFile[]): string {
  const values: Record<string, string> = {};
  for (const [name, value] of Object.entries(refusal)) {
    values[name] = typeof value === "number" ? amount(value) : value;
  }
  if (refusal.code === "too_large" || refusal.code === "value_too_long") {
    values.limit = size(refusal.limit);
  }
  if (refusal.code === "duplicate") {
    values.of = files.find(({ id }) => id === refusal.of)?.name ?? text.files.another;
  }
  // A newer server could answer with a code this page doesn't know.
  return fill(text.refusals[refusal.code] ?? text.errors.internal, values);
}
