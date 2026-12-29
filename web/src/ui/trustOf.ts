/* Whether the numbers of a test can be used. It is about the test, never about the application. */
import type { AnalysisResult } from "../generated/analysis/AnalysisResult";
import type { RunLoad } from "../generated/analysis/RunLoad";
import type { LoadProblemKind } from "../generated/reading/LoadProblemKind";
import type { LogReport } from "../generated/reading/LogReport";
import type { RunFile } from "../generated/RunFile";
import { fill, text } from "../text/en";
import { amount } from "../text/size";
import { counted } from "../text/when";
import { overOf } from "./readResult";

const words = text.results.trust;
/** Below this share of the planned users, the test was another one. */
const TOO_FEW_USERS = 0.9;
const FAR_TOO_FEW = 0.5;
/** Of the time, in millionths. Users who wait less than this nearly never pause. */
const NO_PAUSES = 50_000;

type Reason = {
  id: string;
  /** In the one line. */
  short: string;
  title: string;
  why: string;
  isStrong: boolean;
  /** The log says more. */
  isInLog?: true;
};

export type Trust = {
  says: string;
  isStrong: boolean;
  reasons: Reason[];
  /** Worth knowing, and no doubt. */
  notes: string[];
  unchecked: string[];
};

const logsOf = (files: readonly RunFile[]): LogReport[] =>
  files.flatMap(({ left_out: leftOut, state, outcome }) =>
    !leftOut && state === "read" && outcome?.kind === "log" ? [outcome] : [],
  );

type OwnFailures = Pick<AnalysisResult, "own_failures" | "own_failures_decide">;

/** Without ports, only the failures in the results are wrong. The others change times too. */
const spoils = (
  problem: LoadProblemKind,
  { own_failures: own, own_failures_decide }: OwnFailures,
) => problem !== "out_of_ports" || own === 0 || own_failures_decide;

/** So much went wrong with the load generator that the numbers say nothing about the application. */
export const loadGeneratorDecides = (result: OwnFailures, files: readonly RunFile[]) =>
  result.own_failures_decide ||
  logsOf(files).some((log) => log.problems.some(({ problem }) => spoils(problem, result)));

function fromLoadGenerator(result: AnalysisResult, logs: readonly LogReport[]): Reason[] {
  const problems = [...new Set(logs.flatMap((log) => log.problems.map((one) => one.problem)))];
  const { kinds, what } = text.loadGenerator;
  const { own_failures: own, own_failures_decide: decides, clues } = result;
  const alone = clues.flatMap(({ seen }) =>
    seen.type === "shared" && seen.by.type === "load_generator" ? [seen.by.name] : [],
  );
  return [
    ...(own > 0
      ? [
          {
            id: "own",
            short: words.own,
            title: counted(text.results.ownFailures, own),
            why: text.results.ownFailures.why,
            isStrong: decides,
          },
        ]
      : []),
    ...problems.map((problem) => ({
      id: problem,
      short: words.log[problem],
      title: kinds[problem],
      why: what[problem],
      isStrong: spoils(problem, result),
      isInLog: true as const,
    })),
    ...[...new Set(alone)].map((name) => ({
      id: `alone ${name}`,
      short: fill(words.alone.short, { name }),
      title: fill(words.alone.short, { name }),
      why: words.alone.why,
      isStrong: false,
    })),
  ];
}

function fromLoad({ planned, most_users: most, without_request: idle }: RunLoad): Reason[] {
  const users = fill(words.users.short, {
    most: amount(most),
    planned: amount(planned?.users ?? 0),
  });
  const share = planned && !planned.by_property ? most / planned.users : 1;
  return [
    ...(planned && share < TOO_FEW_USERS
      ? [
          {
            id: "users",
            short: users,
            title: users,
            why: words.users.why,
            isStrong: share < FAR_TOO_FEW,
          },
        ]
      : []),
    ...(idle !== null && idle < NO_PAUSES
      ? [{ id: "pauses", ...words.pauses, isStrong: false }]
      : []),
  ];
}

function notesOf({ planned, most_users: most, counted_once: once, generators: all }: RunLoad) {
  return [
    ...(once ? [fill(words.once, { count: amount(all) })] : []),
    ...(planned?.by_property
      ? [fill(words.property, { planned: amount(planned.users), most: amount(most) })]
      : []),
  ];
}

export function trustOf(result: AnalysisResult, files: readonly RunFile[]): Trust {
  const { load, judged, grouped_by: groupedBy } = result;
  const logs = logsOf(files);
  const tooFew = judged ? overOf(judged).tooFew : 0;
  const all: Reason[] = [
    ...fromLoadGenerator(result, logs),
    ...(load ? fromLoad(load) : []),
    ...(tooFew > 0
      ? [
          {
            id: "few",
            short: counted(words.few, tooFew),
            title: counted(words.few, tooFew),
            why: words.few.why,
            isStrong: false,
          },
        ]
      : []),
    ...(groupedBy === "label" ? [{ id: "script", ...words.script, isStrong: false }] : []),
  ];
  const reasons = all.toSorted((a, b) => Number(b.isStrong) - Number(a.isStrong));
  const unchecked = [
    ...(logs.length === 0 ? [words.unchecked.log] : []),
    ...(load ? [] : [words.unchecked.load]),
    ...(load && !load.planned ? [words.unchecked.planned] : []),
    ...(load && load.without_request === null ? [words.unchecked.pauses] : []),
  ];
  const [first, ...others] = reasons;
  const isStrong = first?.isStrong ?? false;
  const more = others.length > 0 ? ` ${counted(words.more, others.length)}` : "";
  return {
    says: first
      ? fill(isStrong ? words.dont : words.care, { why: first.short }) + more
      : words.none,
    isStrong,
    reasons,
    notes: load ? notesOf(load) : [],
    unchecked,
  };
}
