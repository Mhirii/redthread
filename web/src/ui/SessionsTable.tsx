import type { Session } from "../generated/Session";
import { fill, text } from "../text/en";
import { Button } from "./Button";

const dateTime = new Intl.DateTimeFormat(text.locale, { dateStyle: "medium", timeStyle: "short" });

function Time({ at }: { at: string }) {
  return <time dateTime={at}>{dateTime.format(new Date(at))}</time>;
}

type Props = {
  sessions: Session[];
  revoking: string | undefined;
  onRevoke: (id: string) => void;
};

export function SessionsTable({ sessions, revoking, onRevoke }: Props) {
  const words = text.sessions;
  return (
    <table className="w-full border-collapse text-left text-sm">
      <caption className="sr-only">{words.title}</caption>
      <thead className="text-content-muted">
        <tr>
          {[words.label, words.kind, words.created, words.lastUsed, words.status].map((heading) => (
            <th key={heading} scope="col" className="px-3 py-2 font-medium">
              {heading}
            </th>
          ))}
          <th scope="col" className="px-3 py-2">
            <span className="sr-only">{words.actions}</span>
          </th>
        </tr>
      </thead>
      <tbody>
        {sessions.map((session) => (
          <tr
            key={session.id}
            className={`border-t border-divider ${session.state === "active" ? "" : "text-content-muted"}`}
          >
            <th scope="row" className="px-3 py-3 font-medium">
              {session.label}
              {session.current ? (
                <span className="ml-2 inline-block rounded-full border border-success px-2 text-xs text-success">
                  {words.current}
                </span>
              ) : null}
            </th>
            <td className="px-3 py-3">{words.kinds[session.kind]}</td>
            <td className="px-3 py-3">
              <Time at={session.created_at} />
            </td>
            <td className="px-3 py-3">
              <Time at={session.last_used_at} />
            </td>
            <td className="px-3 py-3">{words.states[session.state]}</td>
            <td className="h-14 px-3 py-2 text-right">
              {/* This session is ended with "Log out", and ended ones need nothing. */}
              {session.state === "active" && !session.current ? (
                <Button
                  kind="danger"
                  aria-label={fill(words.revokeName, {
                    label: session.label,
                    lastUsed: dateTime.format(new Date(session.last_used_at)),
                  })}
                  disabled={revoking === session.id}
                  onClick={() => {
                    onRevoke(session.id);
                  }}
                >
                  {words.revoke}
                </Button>
              ) : null}
            </td>
          </tr>
        ))}
      </tbody>
    </table>
  );
}
