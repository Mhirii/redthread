export type Bar = {
  id: string;
  name: string;
  /** Said after the name, in small. */
  note?: string;
  /** With its unit. */
  value: string;
  /** Of the longest one, from 0 to 1. */
  share: number;
  over: boolean;
  /** Where its own limit is, in the same measure as `share`. */
  mark?: number | null;
};

type Props = {
  label: string;
  bars: readonly Bar[];
  /** What a screen reader says after a value over the limit. */
  overWords?: string;
  /** Where the limit is, in the same measure as `share`. */
  mark?: number | null;
};

/** One measurement in every run, or how often each thing happened. */
export function Bars({ label, bars, overWords, mark = null }: Props) {
  return (
    // oxlint-disable-next-line jsx-a11y/no-redundant-roles -- without its dots, Safari takes it for no list
    <ul role="list" aria-label={label} className="bar-columns gap-x-2 gap-y-1 text-sm">
      {bars.map(({ id, name, note, value, share, over, mark: own = mark }) => (
        <li key={id} className="col-span-full grid grid-cols-subgrid items-center">
          <span className="leading-tight wrap-anywhere">
            <span>{name}</span>
            {note ? (
              <>
                {" "}
                <span className="text-ink-muted">{note}</span>
              </>
            ) : null}
          </span>
          <span aria-hidden="true" className="relative">
            <span
              className={`block h-3.5 min-w-0.5 rounded-s ${over ? "bg-symptom" : "bg-ink-muted opacity-60"}`}
              style={{ width: `${(share * 100).toFixed(1)}%` }}
            />
            {own === null ? null : (
              <span
                className="absolute -inset-y-1 w-0.5 -translate-x-1/2 bg-ink"
                style={{ left: `${(own * 100).toFixed(1)}%` }}
              />
            )}
          </span>
          <span
            className={`text-right whitespace-nowrap tabular-nums ${over ? "font-semibold" : ""}`}
          >
            {value}
            {over && overWords ? <span className="sr-only">, {overWords}</span> : null}
          </span>
        </li>
      ))}
    </ul>
  );
}
