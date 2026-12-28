export type Bar = {
  id: string;
  name: string;
  /** With its unit. */
  value: string;
  /** Of the longest one, from 0 to 1. */
  share: number;
  over: boolean;
};

type Props = {
  label: string;
  bars: readonly Bar[];
  /** What a screen reader says after a value over the limit. */
  overWords: string;
};

/** One measurement in every run. */
export function Bars({ label, bars, overWords }: Props) {
  return (
    // oxlint-disable-next-line jsx-a11y/no-redundant-roles -- without its dots, Safari takes it for no list
    <ul role="list" aria-label={label} className="bar-columns gap-x-2 gap-y-1 text-sm">
      {bars.map(({ id, name, value, share, over }) => (
        <li key={id} className="col-span-full grid grid-cols-subgrid items-center">
          <span className="leading-tight wrap-anywhere">{name}</span>
          <span aria-hidden="true">
            <span
              className={`block h-3.5 min-w-0.5 rounded-s ${over ? "bg-symptom" : "bg-ink-muted opacity-60"}`}
              style={{ width: `${(share * 100).toFixed(1)}%` }}
            />
          </span>
          <span
            className={`text-right whitespace-nowrap tabular-nums ${over ? "font-semibold" : ""}`}
          >
            {value}
            {over ? <span className="sr-only">, {overWords}</span> : null}
          </span>
        </li>
      ))}
    </ul>
  );
}
