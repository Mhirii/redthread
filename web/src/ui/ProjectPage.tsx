import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";

import { api } from "../api";
import {
  campaignQuery,
  campaignsQuery,
  projectQuery,
  projectsQuery,
  whatIsMissing,
} from "../api/queries";
import { fill, text } from "../text/en";
import { BoardLink } from "./BoardLink";
import { LOADING_WAITS } from "../theme/times";
import { boxLook } from "./box";
import { CantShow } from "./CantShow";
import { List } from "./List";
import { LoadingScreen } from "./LoadingScreen";
import { NamedRow } from "./NamedRow";
import { NameForm } from "./NameForm";
import { PageTitle } from "./PageTitle";
import { RowLink } from "./RowLink";

const words = text.campaigns;

function NewCampaign({
  project,
  onCreated,
}: {
  project: string;
  onCreated: (campaign: string) => void;
}) {
  const queries = useQueryClient();
  const create = useMutation({
    mutationFn: async (name: string) => api.createCampaign(project, name),
    onSuccess: (campaign) => {
      void queries.invalidateQueries(campaignsQuery(project));
      void queries.invalidateQueries(projectsQuery);
      onCreated(campaign.id);
    },
  });
  return (
    <section aria-labelledby="new-campaign" className={`flex flex-col gap-4 ${boxLook}`}>
      <h2 id="new-campaign" className="title text-xl">
        {words.new}
      </h2>
      <NameForm
        label={words.name}
        submit={words.create}
        working={create.isPending || create.isSuccess}
        error={create.error}
        onName={(name) => {
          create.mutate(name);
        }}
      />
    </section>
  );
}

/** A project with its campaigns. */
export function ProjectPage({
  project: id,
  onCreated,
}: {
  project: string;
  onCreated: (campaign: string) => void;
}) {
  const queries = useQueryClient();
  const project = useQuery(projectQuery(id));
  const campaigns = useQuery(campaignsQuery(id));
  const broken = whatIsMissing(project, campaigns);
  if (broken) return <CantShow title={words.broken} what={broken} />;
  if (!project.data || !campaigns.data)
    return <LoadingScreen now={words.loading} wait={LOADING_WAITS} />;
  const { name, role } = project.data;
  const editor = role !== "view";
  return (
    <main className="mx-auto flex max-w-200 flex-col gap-6 p-6 pb-20">
      <header className="flex flex-col gap-2 on-board">
        <BoardLink to="/projects">{text.projects.title}</BoardLink>
        <PageTitle tab={fill(words.tab, { name })}>{name}</PageTitle>
      </header>
      <section aria-label={words.title} className={`flex flex-col gap-4 ${boxLook}`}>
        <h2 className="title text-xl">{words.title}</h2>
        {campaigns.data.length > 0 ? (
          <List label={words.title}>
            {campaigns.data.map((campaign) => (
              <NamedRow
                key={campaign.id}
                name={campaign.name}
                title={
                  editor ? (
                    <RowLink to="/campaigns/$campaign" params={{ campaign: campaign.id }}>
                      {campaign.name}
                    </RowLink>
                  ) : (
                    campaign.name
                  )
                }
                rename={
                  editor
                    ? async (next) => {
                        const renamed = await api.renameCampaign(campaign.id, next);
                        queries.setQueryData(campaignQuery(campaign.id).queryKey, renamed);
                        await queries.invalidateQueries(campaignsQuery(id));
                      }
                    : undefined
                }
              />
            ))}
          </List>
        ) : (
          <p>{editor ? words.empty : words.nothingYet}</p>
        )}
        {editor ? null : <p className="text-sm text-ink-muted">{words.notPublished}</p>}
      </section>
      {editor ? <NewCampaign project={id} onCreated={onCreated} /> : null}
    </main>
  );
}
