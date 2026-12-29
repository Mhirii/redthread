/* Which metrics left their usual range when the first incident began. No cause: with many, some move by chance. */
import type { AnalysisResult } from "../generated/analysis/AnalysisResult";
import type { MetricCurve } from "../generated/MetricCurve";

const MINUTE = 60_000;
/** Left out before the incident, because a cause can move first. */
const GAP = 2 * MINUTE;
const LONGEST = 15 * MINUTE;
const SHORTEST = 3 * MINUTE;
/** How long after it began they have to have moved. */
const BEGINNING = 5 * MINUTE;
const BEFORE = 5;
const AFTER = 3;
/** With more users than that, a curve follows them. */
const SAME_USERS = 0.1;

export type Moved = {
  curve: MetricCurve;
  before: { least: number; most: number };
  /** The middle value at the beginning of the incident. */
  now: number;
};

type Time = { start: number; end: number };

const within = ({ points }: MetricCurve, { start, end }: Time) =>
  points.filter(([at]) => at >= start && at < end).map(([, value]) => value);

const middleOf = (values: number[]) =>
  values.toSorted((a, b) => a - b)[Math.floor(values.length / 2)] ?? 0;

/** The time just before it with as many users, or null when that is too short. */
function usualTime({ main }: AnalysisResult, incident: Time): Time | null {
  const points = main?.points ?? [];
  const end = incident.start - GAP;
  const first = { start: incident.start, end: Math.min(incident.end, incident.start + BEGINNING) };
  const during = points.filter(({ at }) => at >= first.start && at < first.end);
  const users = middleOf(during.map((point) => point.users ?? 0));
  const isAsMany = (count: number) => Math.abs(count - users) <= users * SAME_USERS;
  const earlier = points.filter(({ at }) => at >= end - LONGEST && at < end);
  const other = earlier.findLast((point) => !isAsMany(point.users ?? 0));
  const start = earlier.find(({ at }) => at > (other?.at ?? -Infinity))?.at;
  return start === undefined || end - start < SHORTEST ? null : { start, end };
}

/** Those that moved most come first. Null when nothing can be said, such as without an incident. */
export function movedMetrics(
  result: AnalysisResult,
  curves: readonly MetricCurve[],
): Moved[] | null {
  const windows = result.judged?.detected.incidents.map(({ window }) => window) ?? [];
  const [incident] = windows.toSorted((a, b) => a.start - b.start);
  const usual = incident ? usualTime(result, incident) : null;
  if (!incident || !usual) return null;
  const beginning = {
    start: incident.start,
    end: Math.min(incident.end, incident.start + BEGINNING),
  };
  const moved = curves.flatMap((curve) => {
    const [before, after] = [within(curve, usual), within(curve, beginning)];
    if (before.length < BEFORE || after.length < AFTER) return [];
    const [least, most] = [Math.min(...before), Math.max(...before)];
    const width = most - least;
    const away = (value: number) => Math.max(value - most, least - value);
    const isOutside = after.every((value) => away(value) > width / 2);
    // A flat one has no width, so it is measured by its own size.
    const by = away(middleOf(after)) / (width || Math.abs(most) || 1);
    return isOutside ? [{ curve, before: { least, most }, now: middleOf(after), by }] : [];
  });
  const sorted = moved.toSorted((a, b) => b.by - a.by);
  return sorted.map(({ curve, before, now }) => ({ curve, before, now }));
}
