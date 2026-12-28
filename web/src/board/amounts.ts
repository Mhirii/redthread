/* How a measured value is written, with its unit. */
import type { Amount } from "../generated/board/Amount";
import { fill, LOCALE, text } from "../text/en";

const words = text.board.values;
const MILLIONTHS = 1_000_000;

const oneDecimal = new Intl.NumberFormat(LOCALE, { maximumFractionDigits: 1 });
const write = (line: string, value: number) => fill(line, { number: oneDecimal.format(value) });

function duration(millis: number): string {
  if (millis < 1000) return write(words.milliseconds, millis);
  if (millis < 60_000) return write(words.seconds, millis / 1000);
  if (millis < 3_600_000) return write(words.minutes, millis / 60_000);
  return write(words.hours, millis / 3_600_000);
}

export function amountText(amount: Amount): string {
  switch (amount.type) {
    case "time":
      return duration(amount.millis);
    case "share":
      return write(words.share, (amount.ratio / MILLIONTHS) * 100);
    default:
      return write(words.perSecond, amount.thousandths / 1000);
  }
}

/** One number for drawing. Only comparable within the same type. */
export function amountNumber(amount: Amount): number {
  switch (amount.type) {
    case "time":
      return amount.millis;
    case "share":
      return amount.ratio;
    default:
      return amount.thousandths;
  }
}

/** The words next to a value that say what its limit is. */
export function againstLimit(value: Amount, limit: Amount): { line: string; within: boolean } {
  const [is, allowed] = [amountNumber(value), amountNumber(limit)];
  if (value.type === "time" && limit.type === "time") {
    const amount = duration(Math.abs(is - allowed));
    const within = is <= allowed;
    return { line: fill(within ? words.left : words.over, { amount }), within };
  }
  const amount = amountText(limit);
  // Requests per second should be high, and everything else low.
  if (limit.type === "per_second") {
    return { line: fill(words.expected, { amount }), within: is >= allowed };
  }
  return { line: fill(words.allowed, { amount }), within: is <= allowed };
}
