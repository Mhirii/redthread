/* Exactly what the client would read. */
import { fill, text } from "../text/en";
import type { Detail, shownWith } from "./detail";
import { Facts } from "./PanelEvidence";

const words = text.board.panel.publish;

export function Shown({ detail, links }: { detail: Detail; links: ReturnType<typeof shownWith> }) {
  const { amount, title, body } = detail;
  return (
    <>
      <div className="mt-4 rounded-m border border-border-control bg-surface-card px-4 py-3 wrap-anywhere">
        <p className="text-lg font-semibold">{[amount, title].filter(Boolean).join(" ")}</p>
        {body ? <p className="mt-1 mb-3 text-ink-muted">{body}</p> : null}
        <Facts detail={detail} />
      </div>
      {links.length > 0 ? (
        <>
          <p className="mt-4">{words.links}</p>
          <ul className="mt-1 list-disc pl-5">
            {links.map(({ link, card, thread }) => (
              <li key={link}>{fill(thread ? words.thread : words.link, { card })}</li>
            ))}
          </ul>
        </>
      ) : null}
      {detail.files.length > 0 ? <p className="mt-4 text-ink-muted">{words.files}</p> : null}
    </>
  );
}
