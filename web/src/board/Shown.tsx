/* Exactly what the client would read. */
import { fill, text } from "../text/en";
import type { CampaignBoard } from "../api/board";
import { type Detail, detailOf, type shownWith } from "./detail";
import { Facts, Without } from "./PanelEvidence";

const words = text.board.panel.publish;

function Read({ detail, several }: { detail: Detail; several?: boolean }) {
  const { amount, without, title, body, runs } = detail;
  return (
    <div className="mt-4 rounded-m border border-border-control bg-surface-card px-4 py-3 wrap-anywhere">
      <p className="text-lg font-semibold">{[amount, title].filter(Boolean).join(" ")}</p>
      {without ? <Without>{without}</Without> : null}
      {body ? <p className="mt-1 mb-3 text-ink-muted">{body}</p> : null}
      {runs.length > 0 ? (
        <p className="mb-3 text-sm text-ink-muted">{fill(words.runs, { runs: runs.join(", ") })}</p>
      ) : null}
      <Facts detail={detail} {...(several ? { several } : {})} />
    </div>
  );
}

type Links = ReturnType<typeof shownWith>;

function LinksToo({ links }: { links: Links }) {
  if (links.length === 0) return null;
  return (
    <>
      <p className="mt-4">{words.links}</p>
      <ul className="mt-1 list-disc pl-5">
        {links.map(({ link, card, thread }) => (
          <li key={link}>{fill(thread ? words.thread : words.link, { card })}</li>
        ))}
      </ul>
    </>
  );
}

export function Shown({ detail, links }: { detail: Detail; links: Links }) {
  return (
    <>
      <Read detail={detail} />
      <LinksToo links={links} />
      {detail.files.length > 0 ? <p className="mt-4 text-ink-muted">{words.files}</p> : null}
    </>
  );
}

type Several = {
  campaign: CampaignBoard;
  /** What the report will say with them. */
  says: readonly string[];
  cards: readonly string[];
  /** To cards that the client sees already. */
  links: Links;
};

/** Several cards at once, with the links between them. */
export function ShownSeveral({ campaign, says, cards, links }: Several) {
  const details = cards.flatMap((card) => detailOf(campaign, card) ?? []);
  return (
    <>
      <section
        // oxlint-disable-next-line jsx-a11y/no-noninteractive-tabindex -- the arrow keys scroll it
        tabIndex={0}
        aria-label={words.all}
        className="max-h-100 overflow-y-auto pr-1"
      >
        {says.length > 0 ? <h3 className="mt-4 font-semibold">{words.report}</h3> : null}
        {says.map((line) => (
          <p key={line} className="mt-2 wrap-anywhere">
            {line}
          </p>
        ))}
        {says.length > 0 ? <h3 className="mt-6 font-semibold">{words.board}</h3> : null}
        {details.map((detail) => (
          <Read key={detail.id} detail={detail} several />
        ))}
      </section>
      {details.length > 1 ? <p className="mt-4">{words.between}</p> : null}
      <LinksToo links={links} />
      {details.some(({ files }) => files.length > 0) ? (
        <p className="mt-2 text-ink-muted">{words.files}</p>
      ) : null}
    </>
  );
}
