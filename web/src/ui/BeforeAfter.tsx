import { Icon } from "./Icon";

type Side = { name: string; line: string };
type Props = {
  before: Side;
  after: Side;
  /** What a screen reader says between the two. */
  becomes: string;
};

function Box({ side: { name, line }, now = false }: { side: Side; now?: boolean }) {
  return (
    <div
      className={`min-w-0 flex-1 rounded-m border bg-surface-quiet px-3 py-2 text-sm wrap-anywhere text-ink ${now ? "border-good" : "border-border-control"}`}
    >
      {name ? <p className="font-semibold">{name}</p> : null}
      {line ? <p className="text-ink-muted">{line}</p> : null}
    </div>
  );
}

/** What a change would do: the old and the new sentence. */
export function BeforeAfter({ before, after, becomes }: Props) {
  return (
    <div className="flex items-stretch gap-2">
      <Box side={before} />
      <span className="flex flex-none items-center">
        <Icon name="right" size={18} />
        <span className="sr-only">{becomes}</span>
      </span>
      <Box now side={after} />
    </div>
  );
}
