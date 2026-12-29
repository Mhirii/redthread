/** At most this many points, of 10 s each. More is part of the test. */
const MOST = 3;
/** Of the usual number of requests. When a test stops, those that still run aren't all counted. */
const ENOUGH = 0.9;

/** The response times without those of the last seconds, when fewer requests than usual ran. They only
 *  make the line jump. */
export function steadyEnd(
  time: readonly (number | null)[],
  hits: readonly number[],
): readonly (number | null)[] {
  const usual = hits.toSorted((a, b) => a - b)[Math.floor(hits.length / 2)] ?? 0;
  const last = hits.slice(-MOST).findLastIndex((count) => count >= usual * ENOUGH);
  return time.slice(0, Math.max(0, hits.length - MOST) + last + 1);
}
