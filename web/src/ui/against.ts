/* Measured values next to their limit. Rounding must never show another verdict than the server's. */
import { amountText } from "../board/amounts";
import type { Amount } from "../generated/analysis/Amount";
import type { Limit } from "../generated/analysis/Limit";
import type { LimitCheck } from "../generated/analysis/LimitCheck";
import { fill, LOCALE, text } from "../text/en";
import { amount } from "../text/size";

const units = text.board.values;
const words = text.results.sla;
/** Shares are in millionths, so these are all of their digits in percent. */
const MOST_DIGITS = 4;
const PERCENT = 10_000;
const SECOND = 1_000;
/** Below, one digit of a second says too little. */
const SMALL = 100;

const plain = (value: number) =>
  value.toLocaleString(LOCALE, { maximumFractionDigits: MOST_DIGITS });

/** Never rounded. */
export const exactTime = (millis: number) =>
  millis < SECOND
    ? fill(units.milliseconds, { number: amount(millis) })
    : fill(units.seconds, { number: plain(millis / SECOND) });
export const exactShare = (ratio: number) => fill(units.share, { number: plain(ratio / PERCENT) });

type Against = {
  /** Null when there is none. */
  limit: number | null;
  /** What the server says. It rounds down, so the value can be the limit itself. */
  isOver: boolean;
};

/** With as few digits as say on which side of the limit it is, and that it isn't 0. */
function near(
  value: number,
  { limit, isOver }: Against,
  fewest: number,
  write: (digits: number) => string,
): string {
  const side = isOver ? 1 : Math.sign(value - (limit ?? 0));
  for (let digits = fewest; digits <= MOST_DIGITS; digits += 1) {
    const shown = Number(value.toFixed(digits));
    const isRight = limit === null || Math.sign(shown - limit) === side;
    if (isRight && (shown !== 0 || value === 0)) return write(digits);
  }
  return isOver ? fill(words.justOver, { value: write(fewest) }) : write(fewest);
}

const inUnit = (unit: string, value: number) => (digits: number) =>
  fill(unit, { number: plain(Number(value.toFixed(digits))) });

export function timeText(millis: number, { limit, isOver }: Against): string {
  if (millis < SECOND) {
    const exact = exactTime(Math.round(millis));
    return isOver && limit !== null && millis <= limit
      ? fill(words.justOver, { value: exact })
      : exact;
  }
  const value = millis / SECOND;
  const against = { limit: limit === null ? null : limit / SECOND, isOver };
  return near(value, against, 1, inUnit(units.seconds, value));
}

export function shareText(ratio: number, { limit, isOver }: Against): string {
  const value = ratio / PERCENT;
  const against = { limit: limit === null ? null : limit / PERCENT, isOver };
  return near(value, against, 1, inUnit(units.share, value));
}

/** A value that no limit is for. */
export function freeText(value: Amount): string {
  if (value.type === "time") return timeText(value.millis, { limit: null, isOver: false });
  if (value.type === "share") return shareText(value.ratio, { limit: null, isOver: false });
  return amountText(value);
}

/** With two digits at least, so that the rows of a table line up. */
export function shareInTable(ratio: number, { limit, isOver }: Against): string {
  const value = ratio / PERCENT;
  const against = { limit: limit === null ? null : limit / PERCENT, isOver };
  return near(value, against, 2, (digits) => fill(units.share, { number: value.toFixed(digits) }));
}

/** With as many digits as say on which side of the limit it is. */
const secondsOf = (millis: number, limit: number, isOver: boolean, unit: string) => {
  const value = millis / SECOND;
  return near(value, { limit: limit / SECOND, isOver }, 1, inUnit(unit, value));
};

/** Both in the unit of the limit, so that they can be compared at a glance. */
export function timeOfLimit(millis: number, limit: number, isOver: boolean): string {
  const allowed = exactTime(limit);
  if (limit < SECOND) return fill(words.of, { value: amount(millis), limit: allowed });
  if (millis < SMALL) return fill(words.of, { value: exactTime(millis), limit: allowed });
  const value = secondsOf(millis, limit, isOver, "{number}");
  return fill(words.of, { value, limit: allowed });
}

/** The same without the limit, for where that stands once for a whole row. */
export function timeBesideLimit(millis: number, { limit, isOver }: Against): string {
  if (limit === null) return timeText(millis, { limit, isOver });
  if (limit < SECOND) return fill(units.milliseconds, { number: amount(millis) });
  if (millis < SMALL) return exactTime(millis);
  return secondsOf(millis, limit, isOver, units.seconds);
}

/** Which limit it is, with what was measured, such as "p95 2.1 s". */
export function measuredText(limit: Limit, { measured, outcome }: LimitCheck): string {
  const isOver = outcome === "broken";
  if ("error_rate" in limit) {
    const ratio = measured.type === "share" ? measured.ratio : 0;
    const failed = shareText(ratio, { limit: limit.error_rate, isOver });
    return fill(words.brokenFailed, { failed });
  }
  const millis = measured.type === "time" ? measured.millis : 0;
  if ("average" in limit) {
    const average = timeText(millis, { limit: limit.average, isOver });
    return fill(words.brokenAverage, { average });
  }
  const [percent, allowed] = limit.percentile;
  const time = timeText(millis, { limit: allowed, isOver });
  return fill(words.brokenPercentile, { percent: String(percent), time });
}
