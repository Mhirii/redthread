import { LOCALE } from "./en";

const UNITS = ["byte", "kilobyte", "megabyte", "gigabyte"] as const;

/** A size in the unit that keeps it short, such as "598 MB". */
export function size(bytes: number): string {
  let [value, step] = [bytes, 0];
  // Rounded, 999,999 bytes would be "1,000 kB".
  while (Math.round(value) >= 1_000 && step < UNITS.length - 1) {
    value /= 1_000;
    step += 1;
  }
  return new Intl.NumberFormat(LOCALE, {
    style: "unit",
    unit: UNITS[step] ?? "byte",
    unitDisplay: step === 0 ? "long" : "short",
    maximumFractionDigits: value < 10 ? 1 : 0,
  }).format(value);
}

export const amount = (count: number) => count.toLocaleString(LOCALE);

/** A value of a metric. Small ones, such as shares, keep three digits that count. */
export const measured = (value: number) =>
  Math.abs(value) < 10
    ? value.toLocaleString(LOCALE, { maximumSignificantDigits: 3 })
    : amount(value);
