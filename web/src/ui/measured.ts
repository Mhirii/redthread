/* What the page of a run works out from its measurements. */
import type { Action, Points } from "../api/results";
import type { Slas } from "../generated/analysis/Slas";

const mean = (values: readonly number[]) =>
  values.length === 0 ? null : values.reduce((sum, value) => sum + value, 0) / values.length;

export type PhaseNumbers = { from: number; to: number; p90: number | null; failed: number | null };

/** One row for each phase, from the very points that the chart draws. */
export function numbersOf(points: Points, edges: readonly number[], lasts: number): PhaseNumbers[] {
  const starts = [0, ...edges];
  return starts.map((from, index) => {
    const to = starts[index + 1] ?? lasts;
    const last = index === starts.length - 1;
    const inside = (_: number, place: number) => {
      const at = points.at[place] ?? 0;
      return at >= from && (at < to || (last && at === to && to > from));
    };
    return {
      from,
      to,
      p90: mean(points.p90.filter(inside)),
      failed: mean(points.failed.filter(inside)),
    };
  });
}

const LIMITS = ["p90", "average", "failed"] as const;

/** The limits that count for an action, in the units of its measurements. Null isn't checked. */
export function limitsOf(name: string, { default: all, overrides }: Slas) {
  const own = overrides[name];
  const failed = own?.error_rate ?? all.error_rate;
  return {
    average: own?.average ?? all.average,
    p90: own?.percentiles[90] ?? all.percentiles[90] ?? null,
    failed: failed === null ? null : failed / 1_000_000,
  };
}

export const isOver = (value: number, limit: number | null) => limit !== null && value > limit;

/** With the limit that counts for this action. */
export function against(action: Action, sla: Slas) {
  const limits = limitsOf(action.name, sla);
  const broken = LIMITS.filter((limit) => isOver(action[limit], limits[limit]));
  return { limits, broken, over: broken.length > 0 };
}

export const overIn = (actions: readonly Action[], sla: Slas) =>
  actions.filter((action) => against(action, sla).over).length;

/** The end of an axis, so that half of it is a round number too. */
export function roundUp(value: number): number {
  if (value <= 0) return 1;
  const unit = 10 ** Math.floor(Math.log10(value));
  const steps = [1, 2, 4, 6, 8, 10];
  return unit * (steps.find((step) => step * unit >= value) ?? 10);
}

/** What someone typed as a number, with a comma or a point. Null when it isn't one. */
export function typedNumber(typed: string, whole = false): number | null {
  const trimmed = typed.trim();
  // Among whole numbers, "1,500" and "1.500" are fifteen hundred.
  const thousands = whole && /^\d{1,3}([,.]\d{3})+$/u.test(trimmed);
  const plain = thousands ? trimmed.replaceAll(/[,.]/gu, "") : trimmed.replace(",", ".");
  return /^\d+(\.\d+)?$/u.test(plain) ? Number(plain) : null;
}
