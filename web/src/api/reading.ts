/* Reads what a piece of evidence shows. The server writes times in UTC, and here they become those
   of the reader, as everywhere on the board. */
import { LOCALE } from "../text/en";
import type { Reading, ServerReading } from "./evidence";

const ISO_TIME = /^\d{4}-\d\d-\d\dT[\d:.]+Z$/;
const clock = new Intl.DateTimeFormat(LOCALE, {
  hour: "2-digit",
  minute: "2-digit",
  second: "2-digit",
  hourCycle: "h23",
});

/** Anything else stays as it is. */
const localTime = (words: string) =>
  ISO_TIME.test(words) ? clock.format(Date.parse(words)) : words;

export function inLocalTime<T extends Reading | ServerReading>(reading: T): T {
  if (reading.type !== "drawing") return reading;
  const { drawing } = reading;
  if (drawing.kind === "log") {
    const lines = drawing.lines.map((line) => ({ ...line, at: localTime(line.at) }));
    return { ...reading, drawing: { ...drawing, lines } };
  }
  if (drawing.kind === "heat") {
    return { ...reading, drawing: { ...drawing, columns: drawing.columns.map(localTime) } };
  }
  return reading;
}
