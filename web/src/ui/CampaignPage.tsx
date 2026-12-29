import { useMutation, useQueries, useQuery, useQueryClient } from "@tanstack/react-query";

import { api } from "../api";
import {
  analysisQuery,
  campaignQuery,
  projectQuery,
  projectsQuery,
  runQuery,
  runsQuery,
  whatIsMissing,
} from "../api/queries";
import type { ListedRun } from "../generated/ListedRun";
import { addFiles } from "../state/uploads";
import { fill, text } from "../text/en";
import { counted } from "../text/when";
import { LOADING_WAITS } from "../theme/times";
import { boxLook } from "./box";
import { Button } from "./Button";
import { CampaignSla } from "./CampaignSla";
import { CantShow } from "./CantShow";
import { Icon } from "./Icon";
import { List, ListRow } from "./List";
import { Loading } from "./Loading";
import { LoadingScreen } from "./LoadingScreen";
import { CampaignBar } from "./PageBar";
import { DownloadReport } from "./DownloadReport";
import { DropArea } from "./DropArea";
import { ErrorNotice } from "./Notice";
import { PageTitle } from "./PageTitle";
import { RowLink } from "./RowLink";
import { DropHere } from "./RunFiles";
import { aboutRun, runName } from "./runName";
import { type ComparedRun, RunsTable, Said } from "./RunsTable";
import { ToFetch } from "./ToFetch";
import { comparedRuns, isWaitingForScript, type Verdict, verdictOf } from "./compareRuns";

const words = text.runs;

/** What someone has to know about its files before opening it. */
function filesOf({ working, read, stopped }: ListedRun["files"]) {
  if (stopped > 0) {
    return (
      <span className="inline-flex items-center gap-1.5 text-sm font-medium text-symptom">
        <Icon name="warning" />
        {counted(words.filesStopped, stopped)}
      </span>
    );
  }
  if (working > 0) return counted(words.filesWorking, working);
  return read > 0 ? counted(words.filesRead, read) : words.noFiles;
}

/** A campaign with its runs beside each other, and the way to its board. */
export function CampaignPage({
  campaign: id,
  onCreated,
}: {
  campaign: string;
  onCreated: (run: string) => void;
}) {
  const queries = useQueryClient();
  const campaign = useQuery(campaignQuery(id));
  const project = useQuery({
    ...projectQuery(campaign.data?.project ?? ""),
    enabled: campaign.data !== undefined,
  });
  const runs = useQuery(runsQuery(id));
  const { compared, others } = comparedRuns(runs.data ?? []);
  // Only the run itself knows that its script is missing. Its page then opens at once, too.
  const details = useQueries({ queries: compared.map(({ run }) => runQuery(run.id)) });
  const waits = details.map(({ data }) => isWaitingForScript(data?.script));
  const analyses = useQueries({
    queries: compared.map(({ run }, index) => analysisQuery(run.id, waits[index])),
  });
  const create = useMutation({
    mutationFn: async (files: File[]) => {
      const { id: run } = await api.createRun(id, { name: null, kind: null });
      // They go on while the page of the run opens.
      void addFiles(run, files, [], async () => queries.invalidateQueries(runQuery(run)));
      return run;
    },
    onSuccess: (run) => {
      void queries.invalidateQueries(runsQuery(id));
      void queries.invalidateQueries(projectsQuery);
      onCreated(run);
    },
  });
  const broken = whatIsMissing(campaign, runs, project);
  if (broken) return <CantShow title={words.broken} what={broken} />;
  if (!campaign.data || !runs.data || !project.data)
    return <LoadingScreen now={words.loading} wait={LOADING_WAITS} />;
  const { name } = campaign.data;
  const isEmpty = runs.data.length === 0;
  // Until each is there, a run would jump from the list into the table.
  const isAsking = analyses.some(({ isPending }) => isPending);
  const columns: ComparedRun[] = [];
  const listed: { one: ListedRun; verdict: Verdict | null }[] = [];
  for (const [index, one] of compared.entries()) {
    const analysis = analyses[index]?.data;
    const waitsForScript = waits[index] ?? false;
    if (analysis?.result) {
      columns.push({ listed: one, analysis, waitsForScript, files: details[index]?.data?.files });
    } else {
      const verdict = analysis
        ? verdictOf(analysis, waitsForScript)
        : ({ says: words.table.broken, tone: "look" } as const);
      // The newest first, unlike in the table.
      listed.unshift({ one, verdict });
    }
  }
  listed.push(...others.map((one) => ({ one, verdict: null })));
  const start = (files: File[]) => {
    if (!create.isPending && !create.isSuccess) create.mutate(files);
  };
  const page = (
    <>
      <CampaignBar
        campaign={campaign.data}
        here="runs"
        end={
          <Button
            look={isEmpty ? "plain" : "main"}
            working={create.isPending || create.isSuccess}
            onClick={() => {
              start([]);
            }}
          >
            {words.new}
          </Button>
        }
      />
      <main className="mx-auto flex w-full max-w-360 flex-col gap-5 p-6 pb-20">
        <header className="flex flex-wrap items-end justify-between gap-4 on-board">
          <div className="flex min-w-0 flex-col gap-2">
            <PageTitle tab={fill(words.tab, { name })}>{name}</PageTitle>
            <p className="text-on-board-muted">
              {isEmpty ? words.empty : counted(words.count, runs.data.length)}
            </p>
          </div>
          {project.data.role === "view" ? null : <DownloadReport campaign={campaign.data} />}
        </header>
        <ErrorNotice error={create.error} />
        {isEmpty ? <DropHere onFiles={start} /> : null}
        <CampaignSla campaign={campaign.data} short />
        {isAsking ? (
          <div className={boxLook}>
            <Loading words={words.table.loading} />
          </div>
        ) : null}
        {!isAsking && columns.length > 0 ? <RunsTable runs={columns} /> : null}
        {!isAsking && !isEmpty && project.data.role !== "view" ? (
          <ToFetch campaign={id} name={name} runs={runs.data} withResults={columns.length} />
        ) : null}
        {!isAsking && listed.length > 0 ? (
          <section aria-labelledby="others" className={`flex flex-col gap-4 ${boxLook}`}>
            <h2 id="others" className="title text-xl">
              {columns.length > 0 ? words.others : words.title}
            </h2>
            <List label={columns.length > 0 ? words.others : words.title}>
              {listed.map(({ one: { run, files }, verdict }) => (
                <ListRow
                  key={run.id}
                  title={
                    <RowLink to="/runs/$run" params={{ run: run.id }}>
                      {runName(run)}
                    </RowLink>
                  }
                  detail={aboutRun(run)}
                  end={
                    verdict ? (
                      <div className="flex flex-col gap-1">
                        <Said {...verdict} />
                        {files.stopped > 0 ? filesOf(files) : null}
                      </div>
                    ) : (
                      filesOf(files)
                    )
                  }
                />
              ))}
            </List>
          </section>
        ) : null}
      </main>
    </>
  );
  if (!isEmpty) return page;
  return (
    <DropArea onFiles={start} className="min-h-dvh">
      {page}
    </DropArea>
  );
}
