const colours = {
  symptom: "bg-symptom",
  hypothesis: "bg-hypothesis",
  root_cause: "bg-cause",
  recommendation: "bg-good",
  change: "bg-change",
} as const;

type Props = {
  label: string;
  entries: readonly { colour: keyof typeof colours; name: string }[];
  /** What isn't said by a colour. */
  rest?: string;
};

/** What the colours mean. */
export function Legend({ label, entries, rest }: Props) {
  return (
    // oxlint-disable-next-line jsx-a11y/no-redundant-roles -- without its dots, Safari takes it for no list
    <ul role="list" aria-label={label} className="flex flex-wrap gap-3 text-sm text-ink-muted">
      {entries.map(({ colour, name }) => (
        <li key={colour} className="flex items-center gap-1.5">
          <span className={`size-3 rounded-s ${colours[colour]}`} />
          {name}
        </li>
      ))}
      {rest ? <li>{rest}</li> : null}
    </ul>
  );
}
