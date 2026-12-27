import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";

import { useRef } from "react";

import { api } from "../api";
import { sessionsQuery } from "../api/queries";
import { text } from "../text/en";
import { Button } from "./Button";
import { ChangePasswordForm } from "./ChangePasswordForm";
import { LogOutOthers } from "./LogOutOthers";
import { DoneMessage, ErrorMessage } from "./Message";
import { PageTitle } from "./PageTitle";
import { SessionsTable } from "./SessionsTable";

export function SessionsPage({ onLoggedOut }: { onLoggedOut: () => void }) {
  const queries = useQueryClient();
  const sessions = useQuery(sessionsQuery);
  const reload = () => queries.invalidateQueries(sessionsQuery);
  const list = useRef<HTMLElement>(null);
  const revoke = useMutation({
    mutationFn: api.revokeSession,
    onSettled: () => {
      // The button that had the focus goes away with the session.
      list.current?.focus();
      return reload();
    },
  });
  const revokeOthers = useMutation({ mutationFn: api.revokeOtherSessions, onSettled: reload });
  const logOut = useMutation({ mutationFn: api.logOut, onSuccess: onLoggedOut });
  const words = text.sessions;
  return (
    <main className="mx-auto flex max-w-5xl flex-col gap-6 p-6">
      <header className="flex items-start justify-between gap-4">
        <div>
          <PageTitle tab={words.tab} size="text-2xl">
            {words.title}
          </PageTitle>
          <p className="text-content-muted">{words.intro}</p>
        </div>
        <Button
          disabled={logOut.isPending}
          onClick={() => {
            logOut.mutate();
          }}
        >
          {words.logOut}
        </Button>
      </header>
      <ErrorMessage error={logOut.error} />

      <section
        ref={list}
        aria-label={words.title}
        tabIndex={-1}
        className="flex flex-col gap-3 outline-none"
      >
        <div className="overflow-x-auto rounded-lg border border-divider bg-panel">
          {sessions.data ? (
            <SessionsTable
              sessions={sessions.data}
              revoking={revoke.isPending ? revoke.variables : undefined}
              onRevoke={revoke.mutate}
            />
          ) : (
            <p className="p-3 text-sm text-content-muted">
              {sessions.isPending ? words.loading : null}
            </p>
          )}
        </div>
        <ErrorMessage error={sessions.error} />
        {sessions.isError ? (
          <div>
            <Button onClick={() => void sessions.refetch()}>{words.retry}</Button>
          </div>
        ) : null}
        <ErrorMessage error={revoke.error} />
        <DoneMessage done={revoke.isSuccess}>{words.revokeDone}</DoneMessage>
        <div>
          <LogOutOthers
            onConfirm={() => {
              revokeOthers.mutate();
            }}
          />
        </div>
        <ErrorMessage error={revokeOthers.error} />
        <DoneMessage done={revokeOthers.isSuccess}>{words.othersDone}</DoneMessage>
      </section>

      <ChangePasswordForm />
    </main>
  );
}
