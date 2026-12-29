import type { MetricCurve } from "../generated/MetricCurve";

/** Curves in the order of their files. */
export function byFile(curves: readonly MetricCurve[]): { file: string; curves: MetricCurve[] }[] {
  const files = new Map<string, MetricCurve[]>();
  for (const curve of curves) files.set(curve.file, [...(files.get(curve.file) ?? []), curve]);
  return [...files].map(([file, own]) => ({ file, curves: own }));
}

/** Which curves have a place. After the `first` ones, each file gives one in turn, so that a large
 *  file doesn't take them all. */
export function curvesInTurn(
  curves: readonly MetricCurve[],
  first: readonly MetricCurve[],
  places: number,
) {
  const files = byFile(curves.filter((curve) => !first.includes(curve)));
  const longest = Math.max(0, ...files.map(({ curves: own }) => own.length));
  const inTurn = Array.from({ length: longest }, (_, turn) =>
    files.flatMap(({ curves: own }) => own.slice(turn, turn + 1)),
  ).flat();
  const shown = [...first, ...inTurn].slice(0, places);
  return { shown, others: byFile(curves.filter((curve) => !shown.includes(curve))) };
}
