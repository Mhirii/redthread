import {
  keepPreviousData,
  queryOptions,
  skipToken,
  type UseQueryResult,
} from "@tanstack/react-query";

import { type Demo, fakeApi, fakeReport } from "./fake";
import { ApiFailure } from "./client";
import { api } from "./index";
import type { Obliteration } from "../generated/Obliteration";
import type { Version } from "./report";
import type { RunAnalysis } from "../generated/RunAnalysis";
import type { MetricCurve } from "../generated/MetricCurve";
import type { RunFile } from "../generated/RunFile";
import type { RunWithFiles } from "../generated/RunWithFiles";
import { PROGRESS_ASKS, RESULT_ASKS } from "../theme/times";

export const meQuery = queryOptions({ queryKey: ["me"], queryFn: api.me });

export const sessionsQuery = queryOptions({ queryKey: ["sessions"], queryFn: api.sessions });

/** The made-up run, as the first one of its campaign or as a later one. */
export const newRunQuery = (first: boolean) =>
  queryOptions({
    queryKey: ["demo", "new-run", first],
    queryFn: async () => {
      // As for the demo boards.
      await api.sessions();
      const { newRun } = await import("./fake/newRun");
      return newRun(first);
    },
  });

export const demoQuery = (demo: Demo) =>
  queryOptions({
    queryKey: ["demo", demo],
    queryFn: async () => {
      // Only this can tell whether someone is logged in.
      await api.sessions();
      const board = await fakeApi(demo);
      return board.load();
    },
    // It never changes, and working it out again would throw away what was done to it.
    staleTime: Infinity,
  });

/** Looks again each time, because the board may have changed since. */
export const reportQuery = (version: Version) =>
  queryOptions({
    queryKey: ["demo", "checkout", "report", version],
    queryFn: async () => {
      // As for the demo boards.
      await api.sessions();
      const report = await fakeReport();
      return report.load(version);
    },
  });

export const workspacesQuery = queryOptions({ queryKey: ["workspaces"], queryFn: api.workspaces });

export const projectsQuery = queryOptions({ queryKey: ["projects"], queryFn: api.projects });

/** For editors only. */
export const releasesQuery = (project: string) =>
  queryOptions({
    queryKey: ["projects", project, "releases"],
    queryFn: async () => api.releases(project),
  });

/** What was found before stays until the next answer is there. */
export const searchQuery = (project: string, words: string) =>
  queryOptions({
    queryKey: ["search", project, words],
    queryFn: async () => api.search(project, words),
    placeholderData: keepPreviousData,
  });

export const projectQuery = (id: string) =>
  queryOptions({ queryKey: ["projects", id], queryFn: async () => api.project(id) });

export const campaignsQuery = (project: string) =>
  queryOptions({
    queryKey: ["projects", project, "campaigns"],
    queryFn: async () => api.campaigns(project),
  });

export const campaignQuery = (id: string) =>
  queryOptions({ queryKey: ["campaigns", id], queryFn: async () => api.campaign(id) });

/** It says which version it is, because the other one stays in sight until it is there. `seq` is
 *  how far the board has come. */
export const campaignReportQuery = (campaign: string, version: Version, seq: number) =>
  queryOptions({
    queryKey: ["campaigns", campaign, "report", version, seq],
    queryFn: async () => ({ version, page: await api.report(campaign, version) }),
  });

/** What a client's file leaves without a reason. It changes with the board, so it is never kept. */
export const unexplainedQuery = (campaign: string) =>
  queryOptions({
    queryKey: ["campaigns", campaign, "unexplained"],
    queryFn: async () => api.unexplained(campaign),
    gcTime: 0,
  });

/** For editors only. The times come from the runs, so it asks again when one more has results. */
export const toFetchQuery = (campaign: string, withResults: number) =>
  queryOptions({
    queryKey: ["campaigns", campaign, "to-fetch", withResults],
    queryFn: async () => api.toFetch(campaign),
    placeholderData: keepPreviousData,
  });

export const runsQuery = (campaign: string) =>
  queryOptions({
    queryKey: ["campaigns", campaign, "runs"],
    queryFn: async () => api.runs(campaign),
  });

/** Whether a worker still has something to do with a run. */
function isMoving(found: RunWithFiles | undefined): boolean {
  if (!found) return false;
  const states = found.files.map((file) => (file.left_out ? null : file.state));
  return [...states, found.script?.state].some((one) => one === "waiting" || one === "reading");
}

export const runQuery = (id: string) =>
  queryOptions({
    queryKey: ["runs", id],
    queryFn: async () => api.run(id),
    refetchInterval: ({ state }) => (isMoving(state.data) ? PROGRESS_ASKS : false),
  });

const isWorkedOut = (analysis: RunAnalysis | undefined) =>
  analysis?.state === "waiting" || analysis?.state === "reading";

/** When to ask again. Only a result with a comparison changes with another run, so the baseline
 *  itself and a campaign without one don't ask. */
export function asksAfter(analysis: RunAnalysis | undefined, waitsForScript: boolean) {
  if (waitsForScript) return false;
  if (isWorkedOut(analysis)) return PROGRESS_ASKS;
  return analysis?.result?.judged?.against ? RESULT_ASKS : false;
}

/** What a run measured. Its key begins like that of the run, so what changes the run asks for both
 *  again. So does the choice of a script, and until then there is nothing to ask for. */
export const analysisQuery = (run: string, waitsForScript = false) =>
  queryOptions({
    queryKey: ["runs", run, "analysis"],
    queryFn: async () => api.analysis(run),
    refetchInterval: ({ state }) => asksAfter(state.data, waitsForScript),
  });

export const hasCurves = ({ kind, state, left_out }: RunFile) =>
  kind === "metrics" && state === "read" && !left_out;

const isOnItsWay = ({ kind, state, left_out }: RunFile) =>
  kind === "metrics" && !left_out && state !== "refused" && state !== "failed";

/** The curves of a run's metrics in a time. Asked for again when a file is read in another way.
 *  Without such a file, there is nothing to ask for. */
export const metricsQuery = (
  run: string,
  files: readonly RunFile[],
  time: { start: number; end: number } | null,
) => {
  const read = files.filter(hasCurves).map(({ id, settings }) => [id, settings] as const);
  return queryOptions({
    queryKey: ["metrics", run, time, read],
    queryFn: time && read.length > 0 ? async () => api.metrics(run, time) : skipToken,
    staleTime: Infinity,
    // Until it is there again after another choice, and not once the last file is gone.
    placeholderData: (before: MetricCurve[] | undefined) =>
      files.some(isOnItsWay) ? before : undefined,
  });
};

/** The script of a run with its results. Only asked for when it is up to date. */
export const scriptQuery = (run: string) =>
  queryOptions({ queryKey: ["script", run], queryFn: async () => api.script(run) });

type Asked = Pick<UseQueryResult, "data" | "error" | "isFetching" | "refetch">;

/** This person may not see it, or not any more. It doesn't say which, as the server doesn't. */
export const isHidden = (error: Error | null) =>
  error instanceof ApiFailure && ["not_found", "forbidden"].includes(error.code);

export const banishedQuery = queryOptions({ queryKey: ["banished"], queryFn: api.banished });

/** Whether to ask again how far it is. A break in the network ends nothing. */
export const obliterationAsks = (found: Obliteration | undefined, error: Error | null) =>
  (found && found.state !== "running") || isHidden(error) ? false : PROGRESS_ASKS;

/** How far the deletion of a project is. Only for the person who asked for it. */
export const obliterationQuery = (project: string) =>
  queryOptions({
    queryKey: ["obliterations", project],
    queryFn: async () => api.obliteration(project),
    refetchInterval: ({ state }) => obliterationAsks(state.data, state.error),
  });

/** The answers that a page can't do without and that failed to come, asked for again together. One
 *  that came before still counts when asking again fails, or a short break in the network would
 *  throw away what someone types. */
export function whatIsMissing(...asked: Asked[]) {
  const missing = asked.filter(
    ({ data, error }) => error && (data === undefined || isHidden(error)),
  );
  const [first] = missing;
  if (!first) return null;
  return {
    error: first.error,
    isFetching: missing.some(({ isFetching }) => isFetching),
    refetch: async () => Promise.all(missing.map(async ({ refetch }) => refetch())),
  };
}
