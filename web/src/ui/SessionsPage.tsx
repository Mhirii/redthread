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

/** How Redthread looks for this person, and everything that is logged in as them. */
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
      <main className="mx-auto flex max-w-300 flex-col gap-6 p-6 pb-20">
        <header className="on-board flex items-end justify-between gap-4">
          <PageTitle tab={words.tab}>{words.title}</PageTitle>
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

        <div className="grid items-start gap-6 lg:grid-cols-2">
          <ThemeBox />
          <div className="flex min-w-0 flex-col gap-6">
            <section
              ref={list}
              aria-labelledby="logins"
              tabIndex={-1}
              className={`flex flex-col gap-4 ${boxLook}`}
            >
              <h2 id="logins" className="title text-xl">
                {words.list}
              </h2>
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

            {sessions.data ? (
              <TokensBox tokens={sessions.data.filter(({ kind }) => kind === "token")} />
            ) : null}
            <ChangePasswordForm />
          </div>
        </div>
        {below}
      </main>
    </>
  );
}
