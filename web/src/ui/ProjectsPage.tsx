import { useQueries, useQuery, useQueryClient } from "@tanstack/react-query";
import { Link } from "@tanstack/react-router";
import { useState } from "react";

import { api } from "../api";
import {
  banishedQuery,
  campaignsQuery,
  projectsQuery,
  whatIsMissing,
  workspacesQuery,
} from "../api/queries";
import type { Campaign } from "../generated/Campaign";
import type { Project } from "../generated/Project";
import type { Workspace } from "../generated/Workspace";
import { fill, text } from "../text/en";
import { day } from "../text/when";
import { LOADING_WAITS } from "../theme/times";
import { BanishedProjects } from "./BanishedProjects";
import { boxLook } from "./box";
import { Button } from "./Button";
import { CantShow } from "./CantShow";
import { Choice } from "./Choice";
import { Icon } from "./Icon";
import { Loading } from "./Loading";
import { LoadingScreen } from "./LoadingScreen";
import { NameDialog } from "./NameDialog";
import { ErrorNotice } from "./Notice";
import { PageBar } from "./PageBar";
import { PageTitle } from "./PageTitle";

const words = text.projects;

function aboutProject({ last_run, workspace }: Project, several: boolean): string {
  const parts = [];
  if (last_run) parts.push(fill(words.lastRun, { date: day(last_run) }));
  // With only one, its name says nothing.
  if (several && workspace) parts.push(fill(words.inWorkspace, { name: workspace.name }));
  return parts.join(" ");
}

function NewProject({
  workspaces,
  onCreated,
  onClose,
}: {
  /** Where this person may make one. */
  workspaces: [Workspace, ...Workspace[]];
  onCreated: (project: string) => void;
  onClose: () => void;
}) {
  const queries = useQueryClient();
  const [workspace, setWorkspace] = useState(workspaces[0].id);
  return (
    <NameDialog
      title={words.new}
      label={words.name}
      submit={words.create}
      onName={async (name) => {
        const project = await api.createProject(workspace, name);
        void queries.invalidateQueries(projectsQuery);
        onCreated(project.id);
      }}
      onClose={onClose}
    >
      {workspaces.length > 1 ? (
        <div>
          <p aria-hidden="true" className="font-medium">
            {words.workspace}
          </p>
          <Choice
            label={words.workspace}
            options={workspaces.map(({ id, name }) => ({ value: id, name }))}
            chosen={workspace}
            onChoose={setWorkspace}
          />
        </div>
      ) : null}
    </NameDialog>
  );
}

const linkLook = "rounded-s hover:underline";

/** A project with its campaigns, each one click away. */
function ProjectBox({
  project,
  about,
  campaigns,
  error,
  onNew,
}: {
  project: Project;
  about: string;
  /** Missing until they are there. */
  campaigns: readonly Campaign[] | undefined;
  error: Error | null;
  onNew: () => void;
}) {
  const { id, name, role } = project;
  const isEditor = role !== "view";
  return (
    <section aria-labelledby={`project-${id}`} className={`flex flex-col gap-4 ${boxLook}`}>
      <div className="flex flex-wrap items-baseline justify-between gap-x-4 gap-y-1">
        <h2 id={`project-${id}`} className="min-w-0 title text-xl wrap-anywhere">
          {/* Or Safari's Tab key skips it. */}
          <Link to="/projects/$project" params={{ project: id }} tabIndex={0} className={linkLook}>
            {name}
          </Link>
        </h2>
        <p className="text-sm text-ink-muted">{about}</p>
      </div>
      {campaigns && campaigns.length > 0 ? (
        // oxlint-disable-next-line jsx-a11y/no-redundant-roles -- without its dots, Safari takes it for no list
        <ul role="list" aria-labelledby={`project-${id}`}>
          {campaigns.map((campaign) => (
            <li key={campaign.id} className="border-t border-border-soft">
              <Link
                to="/campaigns/$campaign"
                params={{ campaign: campaign.id }}
                tabIndex={0}
                className={`flex items-center justify-between gap-3 px-2 py-2 font-semibold wrap-anywhere hover:tint-hover ${linkLook}`}
              >
                {campaign.name}
                <Icon name="right" />
              </Link>
            </li>
          ))}
        </ul>
      ) : null}
      {campaigns?.length === 0 ? (
        <p className="text-ink-muted">
          {isEditor ? text.campaigns.empty : text.campaigns.nothingYet}
        </p>
      ) : null}
      {campaigns || error ? null : <Loading words={text.campaigns.loading} />}
      <ErrorNotice error={campaigns ? null : error} />
      {isEditor ? (
        <div className="mt-auto">
          <Button
            size="s"
            aria-label={fill(text.campaigns.newIn, { name })}
            onClick={() => {
              onNew();
            }}
          >
            {text.campaigns.new}
          </Button>
        </div>
      ) : null}
    </section>
  );
}

type Props = {
  onCreated: (project: string) => void;
  onCampaign: (campaign: string) => void;
};

/** Where everybody starts: the projects, and each campaign one click away. */
export function ProjectsPage({ onCreated, onCampaign }: Props) {
  const queries = useQueryClient();
  const projects = useQuery(projectsQuery);
  const workspaces = useQuery(workspacesQuery);
  const banished = useQuery(banishedQuery);
  const campaigns = useQueries({
    queries: (projects.data ?? []).map(({ id }) => campaignsQuery(id)),
  });
  /** What is being made: a project, or a campaign in the project with this ID. */
  const [making, setMaking] = useState<{ in: string | null } | null>(null);
  const broken = whatIsMissing(projects, workspaces);
  if (broken) return <CantShow title={words.broken} what={broken} />;
  if (!projects.data || !workspaces.data)
    return <LoadingScreen now={words.loading} wait={LOADING_WAITS} />;
  const [first, ...others] = workspaces.data.filter(({ role }) => role !== "view");
  const several = workspaces.data.length > 1;
  const close = () => {
    setMaking(null);
  };
  const project = making?.in ?? null;
  return (
    <>
      <PageBar name={words.title} here={null} />
      <main className="mx-auto flex max-w-300 flex-col gap-6 p-6 pb-20">
        <header className="flex items-end justify-between gap-4 on-board">
          <PageTitle tab={words.tab}>{words.title}</PageTitle>
          {first ? (
            <Button
              look="main"
              onClick={() => {
                setMaking({ in: null });
              }}
            >
              {words.new}
            </Button>
          ) : null}
        </header>
        {projects.data.length > 0 ? (
          <div className="grid gap-6 lg:grid-cols-2">
            {projects.data.map((one, index) => (
              <ProjectBox
                key={one.id}
                project={one}
                about={aboutProject(one, several)}
                campaigns={campaigns[index]?.data}
                error={campaigns[index]?.error ?? null}
                onNew={() => {
                  setMaking({ in: one.id });
                }}
              />
            ))}
          </div>
        ) : (
          <p className={boxLook}>{first ? words.empty : words.nothingForYou}</p>
        )}
        {making && project === null && first ? (
          <NewProject workspaces={[first, ...others]} onCreated={onCreated} onClose={close} />
        ) : null}
        {project === null ? null : (
          <NameDialog
            title={text.campaigns.new}
            label={text.campaigns.name}
            submit={text.campaigns.create}
            onName={async (name) => {
              const campaign = await api.createCampaign(project, name);
              void queries.invalidateQueries(campaignsQuery(project));
              void queries.invalidateQueries(projectsQuery);
              onCampaign(campaign.id);
            }}
            onClose={close}
          />
        )}
        {banished.data ? (
          <BanishedProjects projects={banished.data} />
        ) : (
          <ErrorNotice error={banished.error} />
        )}
      </main>
    </>
  );
}
