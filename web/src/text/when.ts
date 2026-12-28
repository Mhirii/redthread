import { LOCALE } from "./en";

const dateTime = new Intl.DateTimeFormat(LOCALE, { dateStyle: "medium", timeStyle: "short" });
const date = new Intl.DateTimeFormat(LOCALE, { dateStyle: "medium" });

const clock = new Intl.DateTimeFormat(LOCALE, {
  hour: "2-digit",
  minute: "2-digit",
  hourCycle: "h23",
});

/** A date with its time, in the timezone of whoever reads it. */
export const when = (at: string | number) => dateTime.format(new Date(at));

export const day = (at: string | number) => date.format(new Date(at));

const short = new Intl.DateTimeFormat(LOCALE, { month: "short", day: "numeric" });

/** Without the year, where a full date follows. */
export const dayAndMonth = (at: number) => short.format(new Date(at));

const exact = new Intl.DateTimeFormat(LOCALE, {
  hour: "2-digit",
  minute: "2-digit",
  second: "2-digit",
  hourCycle: "h23",
});

/** With its seconds, for steps shorter than a minute. */
export const moment = (at: number) => exact.format(new Date(at));

/** Only the time, such as 14:31. */
export const hour = (at: number) => clock.format(new Date(at));

/** The line for one, or the one for any other number. */
export function counted(lines: { one: string; many: string }, count: number): string {
  const line = count === 1 ? lines.one : lines.many;
  return line.replaceAll("{count}", count.toLocaleString(LOCALE));
}
