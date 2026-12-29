import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { useState } from "react";

import { api } from "../api";
import {
  banishedQuery,
  projectQuery,
  projectsQuery,
  whatIsMissing,
  workspacesQuery,
} from "../api/queries";
import type { Project } from "../generated/Project";
import type { Workspace } from "../generated/Workspace";
import { fill, text } from "../text/en";
import { counted, day } from "../text/when";
import { LOADING_WAITS } from "../theme/times";
import { BanishedProjects } from "./BanishedProjects";
import { boxLook } from "./box";
import { CantShow } from "./CantShow";
import { Choice } from "./Choice";
import { List } from "./List";
import { LoadingScreen } from "./LoadingScreen";
import { NamedRow } from "./NamedRow";
import { NameForm } from "./NameForm";
import { ErrorNotice } from "./Notice";
import { PageBar } from "./PageBar";
import { PageTitle } from "./PageTitle";
import { RowLink } from "./RowLink";

const words = text.projects;

function aboutProject({ campaigns, last_run, workspace }: Project, several: boolean): string {
  const parts = [counted(words.campaigns, campaigns)];
  if (last_run) parts.push(fill(words.lastRun, { date: day(last_run) }));
  // With only one, its name says nothing.
  if (several && workspace) parts.push(fill(words.inWorkspace, { name: workspace.name }));
  return parts.join(" ");
}

function NewProject({
  workspaces,
  onCreated,
}: {
  /** Where this person may make one. */
  workspaces: [Workspace, ...Workspace[]];
  onCreated: (project: string) => void;
}) {
  const queries = useQueryClient();
  const [workspace, setWorkspace] = useState(workspaces[0].id);
  const create = useMutation({
    mutationFn: async (name: string) => api.createProject(workspace, name),
    onSuccess: (project) => {
      void queries.invalidateQueries(projectsQuery);
      onCreated(project.id);
    },
  });
  return (
    <section aria-labelledby="new-project" className={`flex flex-col gap-4 ${boxLook}`}>
      <h2 id="new-project" className="title text-xl">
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
      </NameForm>
    </section>
  );
}

export function ProjectsPage({ onCreated }: { onCreated: (project: string) => void }) {
  const queries = useQueryClient();
  const projects = useQuery(projectsQuery);
  const workspaces = useQuery(workspacesQuery);
  const banished = useQuery(banishedQuery);
  const broken = whatIsMissing(projects, workspaces);
  if (broken) return <CantShow title={words.broken} what={broken} />;
  if (!projects.data || !workspaces.data)
    return <LoadingScreen now={words.loading} wait={LOADING_WAITS} />;
  const [first, ...others] = workspaces.data.filter(({ role }) => role !== "view");
  const several = workspaces.data.length > 1;
  return (
    <>
      <PageBar name={words.title} here={null} />
      <main className="mx-auto flex max-w-200 flex-col gap-6 p-6 pb-20">
        <header className="on-board">
          <PageTitle tab={words.tab}>{words.title}</PageTitle>
        </header>
        <section aria-label={words.title} className={boxLook}>
          {projects.data.length > 0 ? (
            <List label={words.title}>
              {projects.data.map((project) => (
                <NamedRow
                  key={project.id}
                  name={project.name}
                  title={
                    <RowLink to="/projects/$project" params={{ project: project.id }}>
                      {project.name}
                    </RowLink>
                  }
                  detail={aboutProject(project, several)}
                  rename={
                    project.role === "view"
                      ? undefined
                      : async (name) => {
                          const renamed = await api.renameProject(project.id, name);
                          queries.setQueryData(projectQuery(project.id).queryKey, renamed);
                          await queries.invalidateQueries(projectsQuery);
                        }
                  }
                />
              ))}
            </List>
          ) : (
            <p>{first ? words.empty : words.nothingForYou}</p>
          )}
        </section>
        {first ? <NewProject workspaces={[first, ...others]} onCreated={onCreated} /> : null}
        {banished.data ? (
          <BanishedProjects projects={banished.data} />
        ) : (
          <ErrorNotice error={banished.error} />
        )}
      </main>
    </>
  );
}
