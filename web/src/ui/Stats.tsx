export type Stat = { value: string; name: string };

/** The few numbers that matter most. Two to four. */
export function Stats({ stats }: { stats: readonly Stat[] }) {
  return (
    <dl className="grid grid-cols-2 gap-5 sm:grid-cols-4">
      {stats.map(({ value, name }) => (
        <div key={name} className="flex min-w-0 flex-col-reverse justify-end">
          <dt className="text-sm text-ink-muted">{name}</dt>
          <dd className="title text-2xl wrap-anywhere">{value}</dd>
        </div>
      ))}
    </dl>
  );
}
