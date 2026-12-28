import type { ForClient } from "../api/report";
import { fill, text } from "../text/en";
import { Icon } from "../ui/Icon";

const words = text.report.client;

type Hidden = ForClient["hidden"][number];

/** What is left out here. Only the editor sees these lines. */
export function HiddenLines({ client, at }: { client: ForClient | null; at: Hidden["at"] }) {
  const here = client?.hidden.filter((hidden) => hidden.at === at) ?? [];
  if (here.length === 0) return null;
  return (
    <ul className="my-3 flex flex-col gap-2">
      {here.map(({ name }) => (
        <li
          key={name}
          className="flex items-center gap-2.5 rounded-m border border-dashed border-border-field px-4 py-2.5 text-ink-muted wrap-anywhere"
        >
          <Icon name="lock" size={13} />
          {fill(words.hidden, { name })}
        </li>
      ))}
    </ul>
  );
}
