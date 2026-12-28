import { useMutation, useQueryClient } from "@tanstack/react-query";

import { api } from "../api";
import { sessionsQuery } from "../api/queries";
import type { Session } from "../generated/Session";
import { fill, LOCALE, text } from "../text/en";
import { Button } from "./Button";
import { useConfirm } from "./Confirm";
import { Icon } from "./Icon";
import { List, ListRow } from "./List";
import { ErrorNotice } from "./Notice";
import { toast } from "./toast";

const dateTime = new Intl.DateTimeFormat(LOCALE, { dateStyle: "medium", timeStyle: "short" });
const when = (at: string) => dateTime.format(new Date(at));

const words = text.sessions;

type Ask = ReturnType<typeof useConfirm>["ask"];

/** Each row does its own revoking, so that one that fails says so whatever the others do. */
function SessionRow({ session, ask }: { session: Session; ask: Ask }) {
  const queries = useQueryClient();
  const revoke = useMutation({
    mutationFn: api.revokeSession,
    onSuccess: () => {
      toast({ message: words.revokeDone });
    },
    onSettled: () => queries.invalidateQueries(sessionsQuery),
  });
  const active = session.state === "active";
  const lastUsed = when(session.last_used_at);
  const end = () => {
    if (!active) return words.states[session.state];
    // This session is ended with "Log out".
    if (session.current) {
      return (
        <span className="inline-flex items-center gap-1.5 text-sm font-medium text-good">
          <Icon name="check" />
          {words.current}
        </span>
      );
    }
    return (
      <Button
        size="s"
        aria-label={fill(words.revokeName, { label: session.label, lastUsed })}
        working={revoke.isPending}
        onClick={(event) => {
          ask(
            event.currentTarget,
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
            event.currentTarget.closest("li"),
          );
        }}
      >
        {words.revoke}
      </Button>
    );
  };
  return (
    <ListRow
      title={session.label}
      detail={fill(words.detail, {
        kind: words.kinds[session.kind],
        lastUsed,
        created: when(session.created_at),
      })}
      end={end()}
      below={active && revoke.error ? <ErrorNotice error={revoke.error} /> : null}
      past={!active}
    />
  );
}

export function SessionsList({ sessions }: { sessions: Session[] }) {
  const { ask, dialog } = useConfirm();
  return (
    <>
      <List label={words.title}>
        {sessions.map((session) => (
          <SessionRow key={session.id} session={session} ask={ask} />
        ))}
      </List>
      {dialog}
    </>
  );
}
