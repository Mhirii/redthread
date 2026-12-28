import { useMutation, useQueryClient } from "@tanstack/react-query";
import { useState } from "react";

import { api } from "../api";
import { banishedQuery, projectQuery, projectsQuery } from "../api/queries";
import { fill, text } from "../text/en";
import { boxLook } from "./box";
import { Button } from "./Button";
import { useConfirm } from "./Confirm";
import { ErrorNotice } from "./Notice";
import { Obliterating, type ToObliterate } from "./ObliterateDialog";
import { toast } from "./toast";

const words = text.deletion;

/** The two ways to get rid of a project, for its admins. */
export function DeleteProject({
  project,
  onGoing,
  onGone,
}: {
  project: { id: string; name: string };
  /** It is hidden now, and the page is still open. */
  onGoing: () => void;
  /** Leaves the page. */
  onGone: () => Promise<void>;
}) {
  const { id, name } = project;
  const queries = useQueryClient();
  const { ask, dialog } = useConfirm();
  const [toObliterate, setToObliterate] = useState<ToObliterate | null>(null);
  const leave = async () => {
    await onGone();
    queries.removeQueries({ queryKey: projectQuery(id).queryKey });
    void queries.invalidateQueries(projectsQuery);
    void queries.invalidateQueries(banishedQuery);
  };
  const banish = useMutation({
    mutationFn: async () => api.banish(id),
    onSuccess: async () => {
      onGoing();
      toast({ message: fill(words.banished, { name }), long: true });
      await leave();
    },
  });
  const count = useMutation({ mutationFn: async () => api.contents(id) });
  return (
    <section aria-labelledby="delete-project" className={`flex flex-col gap-4 ${boxLook}`}>
      <h2 id="delete-project" className="title text-xl">
        {words.title}
      </h2>
      <p>{words.about}</p>
      <ErrorNotice error={banish.error ?? count.error} />
      <div className="flex flex-wrap gap-2">
        <Button
          working={banish.isPending}
          onClick={(event) => {
            count.reset();
            ask(
              event.currentTarget,
              {
                title: fill(words.banishTitle, { name }),
                consequence: words.banishConsequence,
                keep: words.banishKeep,
                confirm: words.banishConfirm,
              },
              () => {
                banish.mutate();
              },
            );
          }}
        >
          {words.banish}
        </Button>
        <Button
          working={count.isPending}
          onClick={({ currentTarget: by }) => {
            banish.reset();
            count.mutate(undefined, {
              onSuccess: (contents) => {
                setToObliterate({ project, contents, by });
              },
            });
          }}
        >
          {words.obliterate}
        </Button>
      </div>
      {dialog}
      {toObliterate ? (
        <Obliterating
          what={toObliterate}
          onAsked={onGoing}
          onClose={(asked) => {
            setToObliterate(null);
            if (asked) void leave();
          }}
        />
      ) : null}
    </section>
  );
}
