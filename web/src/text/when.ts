import { LOCALE } from "./en";

const dateTime = new Intl.DateTimeFormat(LOCALE, { dateStyle: "medium", timeStyle: "short" });
const date = new Intl.DateTimeFormat(LOCALE, { dateStyle: "medium" });

/** A date with its time, in the timezone of whoever reads it. */
export const when = (at: string | number) => dateTime.format(new Date(at));

export const day = (at: string | number) => date.format(new Date(at));

/** The line for one, or the one for any other number. */
export function counted(lines: { one: string; many: string }, count: number): string {
  const line = count === 1 ? lines.one : lines.many;
  return line.replaceAll("{count}", count.toLocaleString(LOCALE));
}
