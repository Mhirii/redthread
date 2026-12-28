import { fill, text } from "../text/en";
import { day } from "../text/when";

const words = text.results.timeline;

export type PastRun = {
  id: string;
  name: string;
  start: number;
  /** How many users, and how long when that matters. */
  load: string;
  /** How many limits it broke. Null while there is no SLA. */
  over: number | null;
};

const verdict = (over: number | null) => {
  if (over === null) return { line: words.noSla, ink: "", dot: "rounded-full bg-ink-muted" };
  if (over === 0) return { line: words.clean, ink: "text-good", dot: "rounded-full bg-good" };
  const line = fill(words.over, { count: String(over) });
  return { line, ink: "text-cause", dot: "rounded-s bg-cause" };
};

/** All runs of a campaign, in the order they happened. */
export function RunTimeline({ runs }: { runs: readonly PastRun[] }) {
  return (
    // oxlint-disable-next-line jsx-a11y/no-redundant-roles -- without its numbers, Safari takes it for no list
    <ol role="list" aria-label={words.label} className="flex flex-wrap gap-y-6 text-sm">
      {runs.map(({ id, name, start, load, over }) => {
        const { line, ink, dot } = verdict(over);
        return (
          <li
            key={id}
            className="relative min-w-24 flex-1 border-t-2 border-border-control pt-4 pr-2 text-ink-muted"
          >
            <span aria-hidden="true" className={`absolute -top-1.75 left-0 size-3 ${dot}`} />
            <div className="text-base font-semibold wrap-anywhere text-ink">{name}</div>
            <div>{day(start)}</div>
            <div>{load}</div>
            <div className={`mt-1 font-semibold ${ink}`}>{line}</div>
          </li>
        );
      })}
    </ol>
  );
}
