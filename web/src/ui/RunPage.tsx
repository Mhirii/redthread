import { useQuery, useQueryClient } from "@tanstack/react-query";
import { useNavigate } from "@tanstack/react-router";
import { useEffect, useRef } from "react";

import { api } from "../api";
import {
  analysisQuery,
  campaignQuery,
  metricsQuery,
  runQuery,
  whatIsMissing,
} from "../api/queries";
import type { AnalysisResult } from "../generated/analysis/AnalysisResult";
import type { RunAnalysis } from "../generated/RunAnalysis";
import { fill, text } from "../text/en";
import { LOADING_WAITS } from "../theme/times";
import { AboutRun } from "./AboutRun";
import { AgainstBaseline } from "./AgainstBaseline";
import { AnalysisState } from "./AnalysisState";
import { BoardLink } from "./BoardLink";
import { boxLook } from "./box";
import { CampaignSla } from "./CampaignSla";
import { CantShow } from "./CantShow";
import { CluesBox } from "./CluesBox";
import { DropArea } from "./DropArea";
import { GuessedForYou } from "./GuessedForYou";
import { LoadingScreen } from "./LoadingScreen";
import { LogBox } from "./LogBox";
import { MetricsBox } from "./MetricsBox";
import { ErrorNotice } from "./Notice";
import { PageTitle } from "./PageTitle";
import { PutOnBoard } from "./PutOnBoard";
import { NoFiles, RunFiles, useAddFiles, useNotTaken } from "./RunFiles";
import { timeOf } from "./readResult";
import { aboutRun, runName } from "./runName";
import { RunResults } from "./RunResults";
import { ScriptState } from "./ScriptState";
import { SlaBars } from "./SlaBars";
import { TimeSplit } from "./TimeSplit";
import { useKeptFocus } from "./useKeptFocus";
import { useMovedEdges } from "./useMovedEdges";

const words = text.runs;

/** The numbers of each action while there is no verdict that shows them. */
function Actions({ result }: { result: AnalysisResult }) {
  const isByLabel = result.grouped_by === "label";
  return (
    <section aria-labelledby="actions" className={`flex flex-col gap-3 ${boxLook}`}>
      <h2 id="actions" className="title text-xl">
        {isByLabel ? text.results.sla.labels : text.results.sla.actions}
      </h2>
      <SlaBars result={result} />
    </section>
  );
}

/** Someone else's new limits come with a new result, so the campaign is asked for again. */
function useNewLimits(campaign: string | undefined, result: AnalysisResult | null | undefined) {
  const queries = useQueryClient();
  const before = useRef(result);
  useEffect(() => {
    const isNew = before.current !== undefined && result !== before.current;
    before.current = result;
    if (isNew && campaign) void queries.invalidateQueries(campaignQuery(campaign));
  }, [queries, campaign, result]);
}

/** Results that can't be read are as good as none. */
function progressOf({ state }: RunAnalysis) {
  if (state === null || state === "refused") return "missing";
  if (state === "read") return "done";
  return state === "failed" ? "failed" : "running";
}

/** A run with its files and its numbers: dropping files, watching them being read and analyzed, and
 *  saying what was guessed. */
export function RunPage({ run: id }: { run: string }) {
  useKeptFocus();
  const navigate = useNavigate();
  const found = useQuery(runQuery(id));
  const campaign = useQuery({
    ...campaignQuery(found.data?.run.campaign ?? ""),
    enabled: found.data !== undefined,
  });
  const asked = found.data?.script;
  const waitsForScript = asked?.state === "refused" && asked.refusal?.code === "choose_main";
  const analysis = useQuery(analysisQuery(id, waitsForScript));
  useNewLimits(found.data?.run.campaign, analysis.data?.result);
  const compared = analysis.data?.result?.judged?.against;
  // The page also works without its name.
  const baseline = useQuery({
    ...runQuery(compared?.baseline ?? ""),
    enabled: Boolean(compared),
  });
  const { result, edges } = useMovedEdges(id, analysis.data);
  const files = found.data?.files ?? [];
  // Only a finished analysis knows the time of the run.
  const time = result ? timeOf(result) : null;
  const metrics = useQuery(metricsQuery(id, files, time));
  const add = useAddFiles(id, files);
  const notTaken = useNotTaken(id);
  const broken = whatIsMissing(found, campaign, analysis);
  if (broken) return <CantShow title={words.brokenOne} what={broken} />;
  if (!found.data || !campaign.data || !analysis.data)
    return <LoadingScreen now={words.loadingOne} wait={LOADING_WAITS} />;
  const { run, script } = found.data;
  const name = runName(run);
  const isJudged = (result?.judged?.verdicts.verdicts.length ?? 0) > 0;
  const undecided = files.find(
    // Its results don't wait for metrics.
    (file) =>
      file.kind !== "metrics" &&
      !file.left_out &&
      (file.state === "refused" || file.state === "failed"),
  );
  // Its problems get cards too, so the board waits until it is read.
  const readsLog = files.some(
    ({ kind, left_out, state }) =>
      kind === "log" && !left_out && (state === "waiting" || state === "reading"),
  );
  const progress = progressOf(analysis.data);
  const empty = files.length === 0 && notTaken.length === 0;
  return (
    <DropArea onFiles={add} className="flex min-h-dvh flex-col">
      <main className="mx-auto flex w-full max-w-300 flex-1 flex-col gap-6 p-6 pb-20">
        <header className="flex flex-col gap-2 on-board">
          <BoardLink to="/campaigns/$campaign" params={{ campaign: campaign.data.id }}>
            {campaign.data.name}
          </BoardLink>
          <PageTitle tab={fill(words.tab, { name })}>{name}</PageTitle>
          <p className="text-on-board-muted">{aboutRun(run)}</p>
        </header>
        {/* What someone types about the run stays when the first file changes the page around it. */}
        <div className={empty ? "flex flex-col gap-6" : "grid items-start gap-6 lg:grid-cols-5"}>
          <div className="min-w-0 lg:col-span-2">
            {empty ? <NoFiles run={id} /> : <RunFiles run={id} files={files} />}
          </div>
          <div className="flex min-w-0 flex-col gap-6 lg:col-span-3">
            {script ? <ScriptState run={id} script={script} files={files} /> : null}
            <AnalysisState
              analysis={analysis.data}
              hasLimits={campaign.data.sla?.confirmed ?? false}
              waitsForScript={waitsForScript}
              hasResults={files.some((file) => file.kind === "jtl" && !file.left_out)}
            />
            <RunResults
              result={result}
              {...(edges ? { edges } : {})}
              limits={
                <CampaignSla campaign={campaign.data}>
                  {result && isJudged ? <SlaBars result={result} /> : null}
                </CampaignSla>
              }
            >
              {result ? <CluesBox result={result} files={files} /> : null}
              {result ? <TimeSplit result={result} /> : null}
              {result && metrics.data ? (
                <MetricsBox result={result} curves={metrics.data} files={files} />
              ) : null}
              <ErrorNotice error={metrics.error} />
              {result && compared ? (
                <AgainstBaseline
                  result={result}
                  compared={compared}
                  baseline={baseline.data ? runName(baseline.data.run) : null}
                />
              ) : null}
              {result && !isJudged ? <Actions result={result} /> : null}
            </RunResults>
            <LogBox files={files} />
            <AboutRun run={run} files={files} />
            <GuessedForYou files={files} />
          </div>
        </div>
      </main>
      <PutOnBoard
        analysis={progress === "done" && readsLog ? "running" : progress}
        limits={campaign.data.sla?.confirmed ?? false}
        undecided={undecided?.name ?? null}
        script={waitsForScript}
        put={(batch) => api.putOnBoard(id, batch)}
        onDone={() =>
          void navigate({ to: "/campaigns/$campaign/board", params: { campaign: run.campaign } })
        }
      />
    </DropArea>
  );
}
