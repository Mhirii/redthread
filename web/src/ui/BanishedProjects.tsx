import { useMutation, useQueryClient } from "@tanstack/react-query";
import { useState } from "react";

import { api } from "../api";
import type { BanishedProject } from "../generated/BanishedProject";
import { banishedQuery, projectsQuery } from "../api/queries";
import { fill, text } from "../text/en";
import { counted } from "../text/when";
import { boxLook } from "./box";
import { Button } from "./Button";
import { List, ListRow } from "./List";
import { ErrorNotice } from "./Notice";
import { Obliterating, type ToObliterate } from "./ObliterateDialog";
import { toast } from "./toast";

const words = text.deletion;

function BanishedRow({
  project,
  onObliterate,
  onBack,
}: {
  project: BanishedProject;
  onObliterate: (what: ToObliterate) => void;
  /** Its row is about to go, with the button that has the focus. */
  onBack: () => void;
}) {
  const { id, name, workspace, days_left } = project;
  const queries = useQueryClient();
  const back = useMutation({
    mutationFn: async () => api.bringBack(id),
    onSuccess: async () => {
      toast({ message: fill(words.broughtBack, { name }), long: true });
      onBack();
      await Promise.all([
        queries.invalidateQueries(projectsQuery),
        queries.invalidateQueries(banishedQuery),
      ]);
    },
  });
  const count = useMutation({ mutationFn: async () => api.contents(id) });
  const about = [counted(words.daysLeft, days_left)];
  if (workspace) about.push(fill(text.projects.inWorkspace, { name: workspace.name }));
  const error = back.error ?? count.error;
  return (
    <ListRow
      title={name}
      detail={about.join(" ")}
      wideEnd
      end={
        <>
          <Button
            size="s"
            aria-label={fill(words.bringBackWhat, { name })}
            working={back.isPending}
            onClick={() => {
              count.reset();
              back.mutate();
            }}
          >
            {words.bringBack}
          </Button>
          <Button
            size="s"
            aria-label={fill(words.obliterateWhat, { name })}
            working={count.isPending}
            onClick={({ currentTarget: by }) => {
              back.reset();
              count.mutate(undefined, {
                onSuccess: (contents) => {
                  onObliterate({ project, contents, by });
                },
              });
            }}
          >
            {words.obliterate}
          </Button>
        </>
      }
      below={error ? <ErrorNotice error={error} /> : null}
    />
  );
}

/** What this person banished, or another admin did, for as long as it can come back. */
export function BanishedProjects({ projects }: { projects: readonly BanishedProject[] }) {
  const queries = useQueryClient();
  const [toObliterate, setToObliterate] = useState<ToObliterate | null>(null);
  return (
    <>
      {projects.length > 0 ? (
        <section aria-labelledby="banished" className={`flex flex-col gap-4 ${boxLook}`}>
          <div>
            <h2 id="banished" className="title text-xl">
              {words.list}
            </h2>
            <p className="mt-1 text-ink-muted">{words.aboutList}</p>
          </div>
          <List label={words.list}>
            {projects.map((project) => (
              <BanishedRow
                key={project.id}
                project={project}
                onObliterate={setToObliterate}
                onBack={() => {
                  document.querySelector<HTMLElement>("main h1")?.focus();
                }}
              />
            ))}
          </List>
        </section>
      ) : null}
      {/* Outside the list, because its row goes while it is still open. */}
      {toObliterate ? (
        <Obliterating
          what={toObliterate}
          onAsked={() => void queries.invalidateQueries(banishedQuery)}
          onClose={() => {
            setToObliterate(null);
          }}
        />
      ) : null}
    </>
  );
}
