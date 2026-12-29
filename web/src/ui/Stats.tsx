export type Stat = { value: string; name: string; note?: string | null };

const COLUMNS: Record<number, string> = { 2: "", 3: "sm:grid-cols-3" };

type Props = {
  stats: readonly Stat[];
  /** Straight on the board, without a box around them. */
  onBoard?: boolean;
};

/** The few numbers that matter most. Two to four. */
export function Stats({ stats, onBoard = false }: Props) {
  return (
    <dl className={`grid grid-cols-2 gap-5 ${COLUMNS[stats.length] ?? "sm:grid-cols-4"}`}>
      {stats.map(({ value, name, note }) => (
        <div key={name} className="flex min-w-0 flex-col-reverse justify-end">
          <dt
            className={`text-sm wrap-anywhere ${onBoard ? "text-on-board-muted" : "text-ink-muted"}`}
          >
            <span className="block">{name}</span>
            {note ? <span className="block">{note}</span> : null}
          </dt>
          <dd className="title text-2xl wrap-anywhere">{value}</dd>
        </div>
      ))}
    </dl>
  );
}
