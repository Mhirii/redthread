import { type ReactNode, type RefObject } from "react";

import type { CampaignBoard } from "../api/board";
import type { Report, Sentence } from "../api/report";
import { type Detail, detailOf, titleOf } from "../board/detail";
import { EvidenceFile } from "../board/EvidenceFile";
import { Facts } from "../board/PanelEvidence";
import { fill, text } from "../text/en";
import { counted } from "../text/when";
import { Button } from "../ui/Button";
import { Icon, type IconName } from "../ui/Icon";
import { PanelPart } from "../ui/SidePanel";
import { type ClientActions, ForClient } from "./ForClient";
import { kindOf } from "./ReportParagraph";

const words = text.report.beside;

type Line = { id: string; kind: IconName; name: string; onOpen?: () => void };

function Lines({ lines }: { lines: readonly Line[] }) {
  return (
    <ul className="flex flex-col">
      {lines.map(({ id, kind, name, onOpen }) => {
        const inside = (
          <>
            <span data-kind-colour={kind} className="kind-ink">
              <Icon name={kind} />
            </span>
            <span className="min-w-0 wrap-anywhere">{name}</span>
          </>
        );
        const look = "flex min-h-(--control-m) w-full items-center gap-2 px-2 py-1.5 text-left";
        return (
          <li key={id} className="border-t border-border-soft">
            {onOpen ? (
              <button
                type="button"
                // Or Safari's Tab key skips it.
                tabIndex={0}
                onClick={onOpen}
                className={`cursor-pointer rounded-s hover:tint-hover ${look}`}
              >
                {inside}
              </button>
            ) : (
              <div className={look}>{inside}</div>
            )}
          </li>
        );
      })}
    </ul>
  );
}

const Quiet = ({ children }: { children: ReactNode }) => (
  <p className="mb-2 text-ink-muted">{children}</p>
);

/** Something to decide. */
function Asked({
  title,
  children,
  button,
}: {
  title?: string | undefined;
  children: string;
  button: ReactNode;
}) {
  return (
    <div className="my-3 flex flex-col items-start gap-2 rounded-m border-notice border-symptom p-3">
      <div aria-live="polite">
        {title ? <p className="font-semibold">{title}</p> : null}
        <p>{children}</p>
      </div>
      {button}
    </div>
  );
}

type Actions = {
  onUpdate: () => void;
  onKeep: (sentence: string) => void;
  onUndo: (sentence: string) => void;
  onSource: (card: string) => void;
  onOpen: (card: string) => void;
  onClose: () => void;
};

type NewsProps = {
  report: Report;
  onUpdate: () => void;
  /** Under the outline, where the board shows through. */
  onBoard?: boolean;
};

export function News({ report, onUpdate, onBoard = false }: NewsProps) {
  const { newRuns, changed, board } = report;
  const button = (
    <Button look="main" onClick={onUpdate}>
      {words.update}
    </Button>
  );
  const [run] = newRuns;
  if (run !== undefined) {
    const covered = counted(words.covers, board.runs - newRuns.length);
    return (
      <Asked
        title={newRuns.length === 1 ? fill(words.newRun, { run }) : words.newRuns}
        button={button}
      >
        {fill(covered, { all: String(board.runs) })}
      </Asked>
    );
  }
  if (changed > 0) {
    return (
      <Asked title={words.moved} button={button}>
        {words.movedBy}
      </Asked>
    );
  }
  return (
    <p className="flex items-center gap-2 border-t border-border-soft py-2">
      <span className={onBoard ? "text-on-board-good" : "text-good"}>
        <Icon name="check" />
      </span>
      {words.upToDate}
    </p>
  );
}

/** How many sentences an update leaves alone. */
export function Own({ report: { written } }: { report: Report }) {
  const own = Object.values(written?.sentences ?? {}).filter(({ edited }) => edited).length;
  if (own === 0) return null;
  return (
    <p className="flex gap-2 border-t border-border-soft py-2">
      <span className="mt-0.5 opacity-70">
        <Icon name="person" />
      </span>
      {counted(words.own, own)}
    </p>
  );
}

/** Whoever wrote these expects them in the report. */
export function Unconnected({ count, look }: { count: number; look: string }) {
  if (count === 0) return null;
  return <p className={look}>{counted(text.report.unconnected, count)}</p>;
}

function Overview({
  campaign,
  report,
  onUpdate,
  onSource,
}: { campaign: CampaignBoard; report: Report } & Actions) {
  const { withoutCause, left } = report;
  return (
    <>
      <Quiet>{words.how}</Quiet>
      <News report={report} onUpdate={onUpdate} />
      <Own report={report} />
      <Unconnected
        count={report.unconnected}
        look="border-t border-border-soft py-2 wrap-anywhere"
      />
      <div className="mt-6">
        {withoutCause.length > 0 ? (
          <PanelPart title={words.noCause}>
            <Quiet>{words.noCauseWhy}</Quiet>
            <Lines
              lines={withoutCause.map(({ name, card }): Line => {
                const line = { id: name, name, kind: "symptom" as const };
                if (!card || !kindOf(campaign, card)) return line;
                return Object.assign(line, {
                  onOpen: () => {
                    onSource(card);
                  },
                });
              })}
            />
          </PanelPart>
        ) : null}
        <PanelPart title={words.left}>
          <Quiet>
            {fill(words.leftWhat, {
              ideas: counted(words.ideas, left.ideas),
              questions: counted(words.questions, left.questions),
              ruledOut: counted(words.ruledOut, left.ruledOut),
            })}
          </Quiet>
        </PanelPart>
      </div>
    </>
  );
}

function AboutParagraph({
  campaign,
  sentence,
  ...actions
}: { campaign: CampaignBoard; sentence: Sentence } & Actions) {
  const { id, rests_on, measured: isMeasured, changed, edited, instead } = sentence;
  const [only] = rests_on.length === 1 ? rests_on : [];
  const detail = only ? detailOf(campaign, only) : null;
  return (
    <>
      {changed.length > 0 || instead !== null ? (
        <Asked
          title={instead === null ? undefined : words.instead}
          button={
            <Button
              onClick={() => {
                actions.onKeep(id);
              }}
            >
              {words.stillTrue}
            </Button>
          }
        >
          {instead ?? counted(words.restsOnChanged, changed.length)}
        </Asked>
      ) : null}
      <Quiet>{edited ? words.yours : words.click}</Quiet>
      {edited || instead !== null ? (
        <Button
          onClick={() => {
            actions.onUndo(id);
          }}
        >
          {edited ? words.undo : words.takeOver}
        </Button>
      ) : null}
      <div className="mt-6">
        {rests_on.length > 0 ? (
          <PanelPart title={words.restsOn}>
            <Lines
              lines={rests_on.flatMap((card) => {
                const kind = kindOf(campaign, card);
                if (!kind || kind === "evidence") return [];
                const onOpen = () => {
                  actions.onSource(card);
                };
                return [{ id: card, kind, name: titleOf(campaign, card), onOpen }];
              })}
            />
            {/* Several would push each other away, so those are looked at one by one. */}
            {detail ? (
              <div className="mt-3">
                <Evidence detail={detail} />
              </div>
            ) : null}
          </PanelPart>
        ) : (
          <PanelPart title={isMeasured ? words.measured : words.noCard}>
            <Quiet>{isMeasured ? words.measuredWhy : words.noCardWhy}</Quiet>
          </PanelPart>
        )}
      </div>
    </>
  );
}

/** What a card says, and what was measured for it. */
function Evidence({ detail }: { detail: Detail }) {
  const { body, files } = detail;
  const file = files.find(({ side }) => side === "for") ?? files[0];
  return (
    <>
      <Quiet>{body}</Quiet>
      {file ? (
        <div className="my-3 file p-3">
          <EvidenceFile file={file} number={files.indexOf(file) + 1} small />
        </div>
      ) : null}
      <div className="mt-4">
        <Facts detail={detail} />
      </div>
    </>
  );
}

function AboutCard({
  campaign,
  card,
  onOpen,
}: { campaign: CampaignBoard; card: string } & Actions) {
  const detail = detailOf(campaign, card);
  if (!detail) return <Quiet>{words.goneCard}</Quiet>;
  return (
    <>
      <Evidence detail={detail} />
      <Button
        look="main"
        onClick={() => {
          onOpen(card);
        }}
      >
        {words.openCard}
      </Button>
    </>
  );
}

function titleFor(
  { campaign, card, report }: Pick<Props, "campaign" | "card" | "report">,
  sentence: Sentence | undefined,
) {
  if (card) {
    const detail = detailOf(campaign, card);
    return [detail?.amount, titleOf(campaign, card)].filter(Boolean).join(" ");
  }
  if (sentence) return words.paragraph;
  return report.client ? text.report.client.title : words.title;
}

/** Beside the client's text when the board decides what they see. */
function TheirText({ report, onUpdate }: { report: Report; onUpdate: () => void }) {
  return (
    <>
      <Quiet>{text.report.client.onBoard}</Quiet>
      <News report={report} onUpdate={onUpdate} />
      <Own report={report} />
    </>
  );
}

type Props = {
  campaign: CampaignBoard;
  report: Report;
  /** The card that is looked at, before the paragraph. */
  card: string | null;
  sentence: string | null;
  heading: RefObject<HTMLHeadingElement | null>;
  /** Someone asked what else there is to know. Without that, it only stands under the outline. */
  open: boolean;
  onClient: ClientActions;
} & Actions;

/** What the text rests on, and what the editor has to know about it. */
export function Beside(props: Props) {
  const { campaign, report, card, sentence, heading, open, onClient, ...actions } = props;
  const chosen = sentence === null ? undefined : report.written?.sentences[sentence];
  const kind = card ? kindOf(campaign, card) : null;
  const isIdle = !card && !chosen && !open && !report.client;
  return (
    <aside
      aria-label={words.label}
      className={`${isIdle ? "xl:hidden" : ""} relative border-border-card bg-surface-panel p-4 text-ink max-lg:border-t lg:overflow-y-auto lg:border-l`}
    >
      {card || chosen || open ? (
        <div className="mb-3">
          <Button size="s" onClick={actions.onClose}>
            {words.close}
          </Button>
        </div>
      ) : null}
      {kind && kind !== "evidence" ? (
        <p data-kind-colour={kind} className="flex items-center gap-1.5 kind-ink">
          <Icon name={kind} />
          {text.board.kinds[kind]}
        </p>
      ) : null}
      <h2 ref={heading} tabIndex={-1} className="mb-1 title text-xl wrap-anywhere outline-none">
        {titleFor(props, chosen)}
      </h2>
      {card ? (
        <AboutCard campaign={campaign} card={card} {...actions} />
      ) : chosen ? (
        <AboutParagraph key={chosen.id} campaign={campaign} sentence={chosen} {...actions} />
      ) : report.client?.onBoard ? (
        <TheirText report={report} onUpdate={actions.onUpdate} />
      ) : report.client ? (
        <>
          {report.newRuns.length > 0 ? <News report={report} onUpdate={actions.onUpdate} /> : null}
          <ForClient campaign={campaign} report={report} {...onClient} />
        </>
      ) : (
        <Overview campaign={campaign} report={report} {...actions} />
      )}
    </aside>
  );
}
