import type { ReactNode } from "react";

type Props = {
  /** What each part is called. */
  words: { what: string; why: string; impact: string; hidden: string; warning: string };
  /** Exactly what the client would read. */
  what: ReactNode;
  why: string;
  /** Also the bad news for us. */
  impact: string;
  ifHidden: string;
};

/** The AI asks to show something to the client. All four parts have to be there. */
export function AskToShow({ words, what, why, impact, ifHidden }: Props) {
  if (![why, impact, ifHidden].every((part) => part.trim())) return null;
  return (
    <>
      <dl className="grid gap-3">
        <div>
          <dt className="text-sm font-medium text-ink-muted">{words.what}</dt>
          <dd>{what}</dd>
        </div>
        {[
          [words.why, why],
          [words.impact, impact],
          [words.hidden, ifHidden],
        ].map(([name, part]) => (
          <div key={name}>
            <dt className="text-sm font-medium text-ink-muted">{name}</dt>
            <dd className="wrap-anywhere">{part}</dd>
          </div>
        ))}
      </dl>
      <p className="mt-3 text-sm text-symptom">{words.warning}</p>
    </>
  );
}
