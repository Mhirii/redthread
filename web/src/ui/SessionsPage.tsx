import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { type ReactNode, useRef } from "react";

import { api } from "../api";
import { sessionsQuery } from "../api/queries";
import { text } from "../text/en";
import { boxLook } from "./box";
import { Button } from "./Button";
import { ChangePasswordForm } from "./ChangePasswordForm";
import { useConfirm } from "./Confirm";
import { Loading } from "./Loading";
import { ErrorNotice } from "./Notice";
import { PageTitle } from "./PageTitle";
import { SessionsList } from "./SessionsList";
import { ThemeBox } from "./ThemeBox";
import { toast } from "./toast";
import { TokensBox } from "./TokensBox";

type Props = {
  onLoggedOut: () => void;
  /** Stands on top. It comes from the route too. */
  bar?: ReactNode;
  /** Stands at the end. It comes from the route, since a link needs the router. */
  below?: ReactNode;
};

export function SessionsPage({ onLoggedOut, bar, below }: Props) {
  const queries = useQueryClient();
  const sessions = useQuery(sessionsQuery);
  const list = useRef<HTMLElement>(null);
  const words = text.sessions;
  const revokeOthers = useMutation({
    mutationFn: api.revokeOtherSessions,
    onSuccess: () => {
      toast({ message: words.othersDone });
    },
    onSettled: () => queries.invalidateQueries(sessionsQuery),
  });
  const logOut = useMutation({ mutationFn: api.logOut, onSuccess: onLoggedOut });
  const { ask, dialog } = useConfirm();
  return (
    <>
      {bar}
      <main className="mx-auto flex max-w-200 flex-col gap-6 p-6 pb-20">
        <header className="on-board flex items-start justify-between gap-4">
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
          aria-label={words.list}
          tabIndex={-1}
          className={`flex flex-col gap-4 ${boxLook}`}
        >
          {sessions.data ? (
            <SessionsList sessions={sessions.data.filter(({ kind }) => kind === "browser")} />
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

        <ThemeBox />
        <ChangePasswordForm />
        {sessions.data ? (
          <TokensBox tokens={sessions.data.filter(({ kind }) => kind === "token")} />
        ) : null}
        {below}
      </main>
    </>
  );
}
