/* Between the limits of a campaign and the fields someone types them in. */
import type { Limits } from "../generated/analysis/Limits";
import type { Slas } from "../generated/analysis/Slas";
import { typedNumber } from "./measured";

export const FIELDS = ["average", "p90", "failed", "others"] as const;
type Field = (typeof FIELDS)[number];
type Typed = Record<Field, string>;
export type Wrong = Field | "name" | "none";

/** Errors are typed as a percentage, and kept in millionths. */
const PERCENT = 10_000;

export const NO_LIMITS: Limits = { average: null, percentiles: {}, error_rate: null };

const isEmpty = ({ average, percentiles, error_rate: failed }: Limits) =>
  average === null && failed === null && Object.keys(percentiles).length === 0;

/** What stands in the fields. */
export function written({ average, percentiles, error_rate: failed }: Limits): Typed {
  const others = Object.entries(percentiles).filter(([percent]) => percent !== "90");
  return {
    average: String(average ?? ""),
    p90: String(percentiles[90] ?? ""),
    failed: failed === null ? "" : String(failed / PERCENT),
    others: others.map(([percent, millis]) => `p${percent}: ${millis}`).join(", "),
  };
}

/** What people write behind a time, in milliseconds. */
const UNITS = new Map([
  ["ms", 1],
  ["s", 1_000],
  ["min", 60_000],
]);

/** Reads "5000", "5000 ms" and "5 s" as the same time. */
function millisIn(typed: string): number | null {
  const [, number = typed, unit = "ms"] = /^(.*\d)\s*(ms|s|min)$/iu.exec(typed.trim()) ?? [];
  const inMillis = UNITS.get(unit.toLowerCase()) ?? 1;
  const value = typedNumber(number, inMillis === 1);
  if (value === null) return null;
  // 1.1 s would otherwise be a little more than 1100 ms.
  const millis = inMillis === 1 ? value : Math.round(value * inMillis);
  return Number.isInteger(millis) && millis > 0 ? millis : null;
}

/** Reads "p95: 4000, p99: 6000". */
function percentilesIn(typed: string): Record<number, number> | null {
  const found: Record<number, number> = {};
  for (const part of typed.split(/[,;]\s+/u).filter(Boolean)) {
    const [, percent = "", time = ""] = /^p(\d{1,3})\s*:\s*(.+)$/u.exec(part) ?? [];
    const [number, millis] = [Number(percent), millisIn(time)];
    if (millis === null || number < 1 || number > 100 || number === 90 || number in found)
      return null;
    found[number] = millis;
  }
  return found;
}

/** An empty field isn't checked, or takes the limit of all actions for a single one. */
function limitsIn(typed: Typed): { limits: Limits; wrong: Field[] } {
  const [average, p90, share] = [
    millisIn(typed.average),
    millisIn(typed.p90),
    typedNumber(typed.failed),
  ];
  const failed = share !== null && share <= 100 ? Math.round(share * PERCENT) : null;
  const others = percentilesIn(typed.others.trim());
  const read = { average, p90, failed, others };
  return {
    limits: {
      average,
      percentiles: { ...(p90 === null ? {} : { 90: p90 }), ...others },
      error_rate: failed,
    },
    wrong: FIELDS.filter((field) => typed[field].trim() !== "" && read[field] === null),
  };
}

/** The name of an input: `all.p90`, or `0.p90` for the first single action. */
export const inputName = (row: number | "all", field: Field | "name") => `${row}.${field}`;

/** The limits in a form, and what is wrong with which input, from top to bottom. */
export function slasIn(form: FormData, rows: readonly number[]) {
  const wrong = new Map<string, Wrong>();
  const typedIn = (row: number | "all", field: Field | "name") => {
    const typed = form.get(inputName(row, field));
    return typeof typed === "string" ? typed : "";
  };
  const read = (row: number | "all") => {
    const found = limitsIn({
      average: typedIn(row, "average"),
      p90: typedIn(row, "p90"),
      failed: typedIn(row, "failed"),
      others: typedIn(row, "others"),
    });
    for (const field of found.wrong) wrong.set(inputName(row, field), field);
    return found;
  };
  const all = read("all");
  const overrides = new Map<string, Limits>();
  for (const row of rows) {
    const name = typedIn(row, "name").trim();
    if (name === "" || overrides.has(name)) wrong.set(inputName(row, "name"), "name");
    const { limits, wrong: fields } = read(row);
    if (isEmpty(limits) && fields.length === 0) wrong.set(inputName(row, "average"), "none");
    overrides.set(name, limits);
  }
  if (isEmpty(all.limits) && rows.length === 0 && wrong.size === 0)
    wrong.set(inputName("all", "average"), "none");
  const slas: Slas = { default: all.limits, overrides: Object.fromEntries(overrides) };
  return { slas, wrong };
}
