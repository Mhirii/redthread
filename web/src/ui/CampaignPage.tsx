import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";

import { api } from "../api";
import {
  campaignQuery,
  projectQuery,
  projectsQuery,
  runsQuery,
  whatIsMissing,
} from "../api/queries";
import type { ListedRun } from "../generated/ListedRun";
import { fill, text } from "../text/en";
import { counted } from "../text/when";
import { BarLink } from "./BarLink";
import { BoardLink } from "./BoardLink";
import { LOADING_WAITS } from "../theme/times";
import { boxLook } from "./box";
import { Button } from "./Button";
import { CampaignSla } from "./CampaignSla";
import { CantShow } from "./CantShow";
import { Icon } from "./Icon";
import { List, ListRow } from "./List";
import { LoadingScreen } from "./LoadingScreen";
import { DownloadReport } from "./DownloadReport";
import { ErrorNotice } from "./Notice";
import { PageTitle } from "./PageTitle";
import { RowLink } from "./RowLink";
import { aboutRun, runName } from "./runName";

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

/** A campaign with its runs, and the way to its board. */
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
  const create = useMutation({
    mutationFn: async () => api.createRun(id, { name: null, kind: null }),
    onSuccess: ({ id: run }) => {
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
  return (
    <main className="mx-auto flex max-w-200 flex-col gap-6 p-6 pb-20">
      <header className="flex items-end justify-between gap-4 on-board">
        <div className="flex min-w-0 flex-col gap-2">
          <BoardLink to="/projects/$project" params={{ project: project.data.id }}>
            {project.data.name}
          </BoardLink>
          <PageTitle tab={fill(words.tab, { name })}>{name}</PageTitle>
        </div>
        <div className="flex flex-none gap-2">
          <BarLink to="/campaigns/$campaign/board" params={{ campaign: id }}>
            {text.board.open}
          </BarLink>
          {project.data.role === "view" ? null : <DownloadReport campaign={campaign.data} />}
          <Button
            look="main"
            working={create.isPending || create.isSuccess}
            onClick={() => {
              create.mutate();
            }}
          >
            {words.new}
          </Button>
        </div>
      </header>
      <ErrorNotice error={create.error} />
      <section aria-label={words.title} className={`flex flex-col gap-4 ${boxLook}`}>
        <h2 className="title text-xl">{words.title}</h2>
        {runs.data.length > 0 ? (
          <List label={words.title}>
            {runs.data.map(({ run, files }) => (
              <ListRow
                key={run.id}
                title={
                  <RowLink to="/runs/$run" params={{ run: run.id }}>
                    {runName(run)}
                  </RowLink>
                }
                detail={aboutRun(run)}
                end={filesOf(files)}
              />
            ))}
          </List>
        ) : (
          <p>{words.empty}</p>
        )}
      </section>
      <CampaignSla campaign={campaign.data} />
    </main>
  );
}
