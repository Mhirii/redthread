import type { Run } from "../generated/Run";
import type { RunFile } from "../generated/RunFile";

const SIGNS: readonly [RegExp, NonNullable<Run["kind"]>][] = [
  [/baseline/iu, "baseline"],
  [/stress/iu, "stress"],
  [/scalab/iu, "scalability"],
  [/load/iu, "load"],
];

/** What its results and scripts say about a run, in their names. */
export function guessRun(files: readonly Pick<RunFile, "name" | "kind">[]): {
  name: string | null;
  kind: Run["kind"];
} {
  // Metrics and the log of the load generator say nothing about it.
  const own = files.filter(({ kind }) => kind !== "metrics" && kind !== "log");
  const first = own.find(({ kind }) => kind === "jtl") ?? own[0];
  const plain = first?.name
    .replace(/\.(gz|zip)$/iu, "")
    .replace(/\.[^.]*$/u, "")
    .replaceAll(/[\s_-]+/gu, " ")
    .trim();
  const names = own.map(({ name }) => name);
  const found = SIGNS.find(([sign]) => names.some((name) => sign.test(name)));
  return {
    name: plain ? plain.charAt(0).toUpperCase() + plain.slice(1) : null,
    kind: found?.[1] ?? null,
  };
}
