import { useQuery, useQueryClient } from "@tanstack/react-query";
import { useNavigate } from "@tanstack/react-router";
import { useEffect, useRef, useState } from "react";
import { flushSync } from "react-dom";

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
import { CampaignSla } from "./CampaignSla";
import { CantShow } from "./CantShow";
import { capacitySays } from "./capacity";
import { CluesBox } from "./CluesBox";
import { CopyCommand } from "./CopyCommand";
import { DropArea } from "./DropArea";
import { GuessedForYou } from "./GuessedForYou";
import { Happened } from "./Happened";
import { LoadingScreen } from "./LoadingScreen";
import { LogBox } from "./LogBox";
import { MetricsBox } from "./MetricsBox";
import { ErrorNotice } from "./Notice";
import { PageTitle } from "./PageTitle";
import { CampaignBar } from "./PageBar";
import { PhasesBox } from "./PhasesBox";
import { PutOnBoard } from "./PutOnBoard";
import { NoFiles, RunFiles, useAddFiles, useNotTaken } from "./RunFiles";
import { timeOf } from "./readResult";
import { aboutRun, runName } from "./runName";
import { Numbers } from "./RunResults";
import { runSays } from "./runSays";
import { ScriptState } from "./ScriptState";
import { Tabs } from "./Tabs";
import { Trust } from "./Trust";
import { useKeptFocus } from "./useKeptFocus";
import { useMovedEdges } from "./useMovedEdges";

const words = text.runs;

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
  const [chosen, setChosen] = useState<"happened" | "files" | null>(null);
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
  const takes = result ? capacitySays(result, files) : null;
  const progress = progressOf(analysis.data);
  const empty = files.length === 0 && notTaken.length === 0;
  const hasLimits = campaign.data.sla?.confirmed ?? false;
  const waiting = [undecided !== undefined, waitsForScript, result !== null && !hasLimits];
  const open = waiting.filter(Boolean).length;
  // Until someone picks one: what needs a decision, or else what happened.
  const isRead = result !== null && undecided === undefined && !waitsForScript;
  const shown = chosen ?? (isRead ? "happened" : "files");
  const settings = (
    <div
      className={empty ? "flex flex-col gap-6" : "grid items-start gap-6 lg:grid-cols-2"}
      // Whoever types here isn't taken away when the results come.
      onInput={({ target }) => {
        if (!(target instanceof HTMLInputElement && target.type === "file")) setChosen("files");
      }}
      // Nor whoever decides about a file while there are results already.
      onFocus={() => {
        if (result) setChosen("files");
      }}
    >
      <div className="flex min-w-0 flex-col gap-6">
        {empty ? <NoFiles run={id} /> : <RunFiles run={id} files={files} />}
        {script ? <ScriptState run={id} script={script} files={files} /> : null}
        <GuessedForYou files={files} />
      </div>
      {/* What someone types about the run stays when the first file changes the page around it. */}
      <div className="flex min-w-0 flex-col gap-6">
        <CampaignSla campaign={campaign.data} />
        <AboutRun run={run} files={files} />
      </div>
    </div>
  );
  const happened = result ? (
    <Happened result={result} edges={edges}>
      <CluesBox result={result} files={files} />
      {metrics.data ? <MetricsBox result={result} curves={metrics.data} files={files} /> : null}
      <ErrorNotice error={metrics.error} />
      {result.main ? <PhasesBox result={result} main={result.main} chart={false} /> : null}
      {compared ? (
        <AgainstBaseline
          result={result}
          compared={compared}
          baseline={baseline.data ? runName(baseline.data.run) : null}
        />
      ) : null}
      <LogBox files={files} />
    </Happened>
  ) : (
    <LogBox files={files} />
  );
  return (
    <DropArea
      onFiles={(dropped) => {
        // What becomes of them is said there.
        if (result) setChosen("files");
        add(dropped);
      }}
      className="flex min-h-dvh flex-col"
    >
      <CampaignBar campaign={campaign.data} here="runs" name={name} />
      <main className="mx-auto flex w-full max-w-360 flex-1 flex-col gap-4 px-6 py-4 pb-20">
        <header className="flex flex-wrap items-end justify-between gap-x-8 gap-y-3 on-board">
          <div className="flex min-w-0 flex-1 basis-120 flex-col gap-1">
            <div className="flex flex-wrap items-baseline gap-x-3 text-on-board-muted">
              <PageTitle tab={fill(words.tab, { name })} small>
                {name}
              </PageTitle>
              <p className="text-sm">{aboutRun(run)}</p>
            </div>
            <p className="title text-2xl wrap-anywhere">{runSays(result, analysis.data.state)}</p>
            {takes ? <p className="max-w-160 wrap-anywhere text-on-board-muted">{takes}</p> : null}
          </div>
          {result ? <Numbers result={result} onBoard /> : null}
          {result ? (
            <Trust
              result={result}
              files={files}
              onLog={() => {
                flushSync(() => {
                  setChosen("happened");
                });
                const log = document.querySelector<HTMLElement>("#load-generator");
                log?.scrollIntoView();
                log?.focus({ preventScroll: true });
              }}
            />
          ) : null}
        </header>
        <AnalysisState
          analysis={analysis.data}
          hasLimits={hasLimits}
          waitsForScript={waitsForScript}
          hasResults={files.some((file) => file.kind === "jtl" && !file.left_out)}
        />
        <Tabs
          page
          label={text.results.tabs.label}
          chosen={shown}
          onChoose={setChosen}
          tabs={[
            { value: "happened", name: text.results.tabs.happened, content: happened },
            { value: "files", name: text.results.tabs.files, count: open, content: settings },
          ]}
          end={
            <PutOnBoard
              inline
              analysis={progress === "done" && readsLog ? "running" : progress}
              limits={hasLimits}
              undecided={undecided?.name ?? null}
              script={waitsForScript}
              put={(batch) => api.putOnBoard(id, batch)}
              onDone={() =>
                void navigate({
                  to: "/campaigns/$campaign/board",
                  params: { campaign: run.campaign },
                })
              }
            >
              {result ? (
                <CopyCommand
                  command={fill(text.claudeCode.run, { run: id, campaign: run.campaign })}
                />
              ) : null}
            </PutOnBoard>
          }
        />
      </main>
    </DropArea>
  );
}
