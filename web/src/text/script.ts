import type { Assertion } from "../generated/script/Assertion";
import type { Check } from "../generated/script/Check";
import type { GroupLoad } from "../generated/script/GroupLoad";
import type { ResponsePart } from "../generated/script/ResponsePart";
import type { Setting } from "../generated/script/Setting";
import { fill, LOCALE, text } from "./en";
import { amount } from "./size";
import { counted } from "./when";

type Span = { secs: number; nanos: number };

const words = text.parsed;

/** A time as short as it can be said, such as "90 sec" or "10 min". */
export function span({ secs, nanos }: Span): string {
  const isMinutes = secs >= 60 && secs % 60 === 0 && nanos === 0;
  const isShort = secs === 0 && nanos > 0;
  const [value, unit] = isMinutes
    ? [secs / 60, "minute"]
    : isShort
      ? [nanos / 1e6, "millisecond"]
      : [secs + nanos / 1e9, "second"];
  return new Intl.NumberFormat(LOCALE, { style: "unit", unit }).format(value);
}

/** A value, and how it is written when that isn't the same. */
function setting<T>({ value, written }: Setting<T>, say: (value: T) => string): string {
  if (value === null) return written || words.load.notSet;
  return written.includes("$")
    ? fill(words.load.written, { value: say(value), written })
    : say(value);
}

/** The load of a thread group, name by name. */
export function aboutLoad({
  stage,
  on_error,
  shape,
}: GroupLoad): { name: string; value: string }[] {
  const { names, stages, errors } = words.load;
  const rows = [
    { name: names.stage, value: stages[stage] },
    { name: names.onError, value: errors[on_error] },
  ];
  if (!shape) return [{ name: names.threads, value: words.load.ownShape }, ...rows];
  const { threads, ramp_up, loops, delay, duration } = shape;
  return [
    { name: names.threads, value: setting(threads, amount) },
    { name: names.rampUp, value: setting(ramp_up, span) },
    {
      name: names.loops,
      value: setting(loops, (value) =>
        value === "forever" ? words.load.forever : counted(words.load.times, value.times),
      ),
    },
    ...(duration ? [{ name: names.duration, value: setting(duration, span) }] : []),
    ...(delay ? [{ name: names.delay, value: setting(delay, span) }] : []),
    ...rows,
  ];
}

const part = (of: ResponsePart): string =>
  typeof of === "object"
    ? fill(words.checks.parts.variable, { variable: of.variable })
    : words.checks.parts[of];

function whatItChecks(check: Check): string {
  const say = words.checks;
  if (check === "script") return say.script;
  if ("response" in check) {
    const { of, how, negated, any, texts } = check.response;
    const quoted = texts.map((one) => `“${one}”`).join(any ? say.or : say.and);
    return fill((negated ? say.isNot : say.is)[how], { part: part(of), text: quoted });
  }
  if ("duration" in check)
    return fill(say.duration, { time: setting(check.duration.at_most, span) });
  if ("size" in check) {
    const { of, bytes, order } = check.size;
    return fill(say.size, {
      part: part(of),
      order: say.orders[order],
      bytes: setting(bytes, amount),
    });
  }
  if ("query" in check) {
    const { language, of, query, expected, negated } = check.query;
    const found = fill(say.query, { language: say.languages[language], query, part: part(of) });
    const gives = expected
      ? fill((negated ? say.isNot : say.is)[expected.how], {
          part: found,
          text: `“${expected.text}”`,
        })
      : fill(negated ? say.findsNothing : say.finds, { query: found });
    return gives;
  }
  return fill(say.other, { kind: check.other });
}

export function aboutAssertion({ check, results }: Assertion): string {
  const what = whatItChecks(check);
  return results === "own" ? what : `${what} ${words.checks.results[results]}`;
}
