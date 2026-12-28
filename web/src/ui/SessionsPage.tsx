import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { useRef } from "react";

import { api } from "../api";
import { sessionsQuery } from "../api/queries";
import { fill, text } from "../text/en";
import { boxLook } from "./box";
import { Button } from "./Button";
import { ChangePasswordForm } from "./ChangePasswordForm";
import { useConfirm } from "./Confirm";
import { Loading } from "./Loading";
import { ErrorNotice } from "./Notice";
import { PageTitle } from "./PageTitle";
import { SessionsList } from "./SessionsList";
import { toast } from "./toast";

export function SessionsPage({ onLoggedOut }: { onLoggedOut: () => void }) {
  const queries = useQueryClient();
  const sessions = useQuery(sessionsQuery);
  const reload = () => queries.invalidateQueries(sessionsQuery);
  const list = useRef<HTMLElement>(null);
  const words = text.sessions;
  const revoke = useMutation({
    mutationFn: api.revokeSession,
    onSuccess: () => {
      toast({ message: words.revokeDone });
    },
    onSettled: reload,
  });
  const revokeOthers = useMutation({
    mutationFn: api.revokeOtherSessions,
    onSuccess: () => {
      toast({ message: words.othersDone });
    },
    onSettled: reload,
  });
  const logOut = useMutation({ mutationFn: api.logOut, onSuccess: onLoggedOut });
  const { ask, dialog } = useConfirm();
  return (
    <main className="mx-auto flex max-w-200 flex-col gap-6 p-6">
      <header className="text-on-board flex items-start justify-between gap-4">
        <div>
          <PageTitle tab={words.tab}>{words.title}</PageTitle>
          <p className="mt-1 text-on-board-muted">{words.intro}</p>
        </div>
        <Button
          working={logOut.isPending}
          onClick={() => {
            logOut.mutate();
          }}
        >
          {words.logOut}
        </Button>
      </header>
      <ErrorNotice error={logOut.error} />
      {dialog}

      <section
        ref={list}
        aria-label={words.title}
        tabIndex={-1}
        className={`flex flex-col gap-4 ${boxLook}`}
      >
        {sessions.data ? (
          <SessionsList
            sessions={sessions.data}
            revoking={revoke.isPending ? revoke.variables : undefined}
            onRevoke={(session, button) => {
              ask(
                button,
                {
                  title: words.revokeTitle,
                  consequence: fill(words.revokeConsequence, { label: session.label }),
                  keep: words.revokeKeep,
                  confirm: words.revoke,
                },
                () => {
                  revoke.mutate(session.id);
                },
                // The button goes away with the session, and the row stays.
                button.closest("li"),
              );
            }}
          />
        ) : null}
        {sessions.isPending ? <Loading words={words.loading} /> : null}
        <ErrorNotice
          error={sessions.error}
          actions={
            <Button
              size="s"
              onClick={() => {
                // The button goes away while it loads.
                list.current?.focus();
                void sessions.refetch();
              }}
            >
              {words.retry}
            </Button>
          }
        />
        <ErrorNotice error={revoke.error} />
        <ErrorNotice error={revokeOthers.error} />
        <div>
          <Button
            working={revokeOthers.isPending}
            onClick={(event) => {
              ask(
                event.currentTarget,
                {
                  title: words.othersTitle,
                  consequence: words.othersConsequence,
                  keep: words.othersKeep,
                  confirm: words.othersConfirm,
                },
                () => {
                  revokeOthers.mutate();
                },
              );
            }}
          >
            {words.logOutOthers}
          </Button>
        </div>
      </section>

      <ChangePasswordForm />
    </main>
  );
}
