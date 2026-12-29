import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { useState } from "react";

import { api } from "../api";
import {
  campaignQuery,
  campaignsQuery,
  projectQuery,
  projectsQuery,
  whatIsMissing,
} from "../api/queries";
import { fill, text } from "../text/en";
import { LOADING_WAITS } from "../theme/times";
import { boxLook } from "./box";
import { Button } from "./Button";
import { CantShow } from "./CantShow";
import { DeleteProject } from "./DeleteProject";
import { List } from "./List";
import { LoadingScreen } from "./LoadingScreen";
import { NamedRow } from "./NamedRow";
import { NameDialog } from "./NameDialog";
import { NameForm } from "./NameForm";
import { PageBar } from "./PageBar";
import { PageTitle } from "./PageTitle";
import { ProjectSearch } from "./ProjectSearch";
import { Releases } from "./Releases";
import { RowLink } from "./RowLink";
import { toast } from "./toast";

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
  onGone,
}: {
  project: string;
  onCreated: (campaign: string) => void;
  /** Leaves the page of a project that isn't there any more. */
  onGone: () => Promise<void>;
}) {
  const queries = useQueryClient();
  // Asking again would put "no page here" in the place of what the person still reads.
  const [going, setGoing] = useState(false);
  const [renaming, setRenaming] = useState(false);
  const project = useQuery({ ...projectQuery(id), enabled: !going });
  const campaigns = useQuery({ ...campaignsQuery(id), enabled: !going });
  const broken = whatIsMissing(project, campaigns);
  if (broken) return <CantShow title={words.broken} what={broken} />;
  if (!project.data || !campaigns.data)
    return <LoadingScreen now={words.loading} wait={LOADING_WAITS} />;
  const { name, role } = project.data;
  const editor = role !== "view";
  return (
    <>
      <PageBar project={{ id, name }} here={null} />
      <main className="mx-auto flex max-w-200 flex-col gap-6 p-6 pb-20">
        <header className="flex flex-col gap-2 on-board">
          <div className="flex items-end justify-between gap-4">
            <PageTitle tab={fill(words.tab, { name })}>{name}</PageTitle>
            {editor ? (
              <Button
                aria-label={fill(text.names.renameWhat, { name })}
                onClick={() => {
                  setRenaming(true);
                }}
              >
                {text.names.rename}
              </Button>
            ) : null}
          </div>
        </header>
        {renaming ? (
          <NameDialog
            title={fill(text.names.renameWhat, { name })}
            label={text.names.newName}
            submit={text.names.save}
            now={name}
            onName={async (next) => {
              const renamed = await api.renameProject(id, next);
              queries.setQueryData(projectQuery(id).queryKey, renamed);
              await queries.invalidateQueries(projectsQuery);
              toast({ message: text.names.renamed });
            }}
            onClose={() => {
              setRenaming(false);
            }}
          />
        ) : null}
        <ProjectSearch project={id} editor={editor} />
        <section aria-label={words.title} className={`flex flex-col gap-4 ${boxLook}`}>
          <h2 className="title text-xl">{words.title}</h2>
          {campaigns.data.length > 0 ? (
            <List label={words.title}>
              {campaigns.data.map((campaign) => (
                <NamedRow
                  key={campaign.id}
                  name={campaign.name}
                  title={
                    <RowLink to="/campaigns/$campaign" params={{ campaign: campaign.id }}>
                      {campaign.name}
                    </RowLink>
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
        </section>
        {editor && !going ? <Releases project={id} /> : null}
        {editor ? <NewCampaign project={id} onCreated={onCreated} /> : null}
        {role === "admin" ? (
          <DeleteProject
            project={{ id, name }}
            onGoing={() => {
              setGoing(true);
            }}
            onGone={onGone}
          />
        ) : null}
      </main>
    </>
  );
}
