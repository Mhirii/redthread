import type { Session } from "../generated/Session";
import { fill, text } from "../text/en";
import { Button } from "./Button";
import { Icon } from "./Icon";
import { List, ListRow } from "./List";

const dateTime = new Intl.DateTimeFormat(text.locale, { dateStyle: "medium", timeStyle: "short" });
const when = (at: string) => dateTime.format(new Date(at));

type Props = {
  sessions: Session[];
  revoking: string | undefined;
  onRevoke: (session: Session, button: HTMLElement) => void;
};

export function SessionsList({ sessions, revoking, onRevoke }: Props) {
  const words = text.sessions;
  const end = (session: Session) => {
    if (session.state !== "active") return words.states[session.state];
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
        aria-label={fill(words.revokeName, {
          label: session.label,
          lastUsed: when(session.last_used_at),
        })}
        working={revoking === session.id}
        onClick={(event) => {
          onRevoke(session, event.currentTarget);
        }}
      >
        {words.revoke}
      </Button>
    );
  };
  return (
    <List label={words.title}>
      {sessions.map((session) => (
        <ListRow
          key={session.id}
          title={session.label}
          detail={fill(words.detail, {
            kind: words.kinds[session.kind],
            lastUsed: when(session.last_used_at),
            created: when(session.created_at),
          })}
          end={end(session)}
          past={session.state !== "active"}
        />
      ))}
    </List>
  );
}
