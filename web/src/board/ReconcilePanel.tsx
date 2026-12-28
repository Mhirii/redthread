/* What a new run changed: what is on the board already, and what a person decides. */
import { useEffect, useEffectEvent, useRef } from "react";

import type { CampaignBoard, Fact, Job, Work } from "../api/board";
import type { Amount } from "../generated/board/Amount";
import type { ProposalStatus } from "../generated/board/ProposalStatus";
import { fill, text } from "../text/en";
import { BeforeAfter } from "../ui/BeforeAfter";
import { Button } from "../ui/Button";
import { Icon, type IconName } from "../ui/Icon";
import { KeyHint } from "../ui/KeyHint";
import { PanelPart, SidePanel } from "../ui/SidePanel";
import { amountText } from "./amounts";
import { titleOf } from "./detail";
import { decisionsOf, isBusy, isWorking } from "./jobs";
import { clockText, runName } from "./look";
import { type Asked, waitingOf } from "./proposals";

const words = text.board.reconcile;

const COLOURS: Record<Asked["what"], string> = {
  idea: "text-hypothesis",
  publish: "text-symptom",
  worked: "text-good",
  weaker: "text-symptom",
  stronger: "text-info",
  connect: "text-cause",
  merge: "text-ink-muted",
  file: "text-info",
  reminder: "text-symptom",
  confirm: "text-good",
  answer: "text-good",
  remove: "text-symptom",
  change: "text-ink-muted",
};

type FactLook = {
  icon: IconName;
  colour: string;
  line: string;
  value: string;
  card: string | null;
};

/** Without any error left it is inside every limit, also where its card names none. */
function isInside({ board }: CampaignBoard, card: string | undefined, after: Amount): boolean {
  if (after.type === "share" && after.ratio === 0) return true;
  const kind = card === undefined ? undefined : board.nodes[card]?.content.kind;
  return kind?.type === "symptom" && kind.measured?.limit != null;
}

/** Undone since, so that it can be brought again. */
const isUndone = ({ board }: CampaignBoard, { reconciled }: Work) =>
  reconciled !== null &&
  (reconciled.undone === true ||
    reconciled.facts.some((fact) => "card" in fact && !board.nodes[fact.card]) ||
    reconciled.proposals.some(
      (id) => (board.proposals[id]?.status ?? "withdrawn") === "withdrawn",
    ));

function factLook(campaign: CampaignBoard, fact: Fact): FactLook {
  const { facts } = words;
  switch (fact.type) {
    case "run":
      return {
        icon: "runs",
        colour: "text-info",
        line: fill(facts.run, { name: fact.name }),
        value: fill(facts.runCount, { number: String(fact.number) }),
        card: null,
      };
    case "gone": {
      const count = fact.cards.length;
      const [before, after] = [amountText(fact.before), amountText(fact.after)];
      return {
        icon: "check",
        colour: "text-good",
        line:
          count === 1
            ? fill(
                isInside(campaign, fact.cards[0], fact.after)
                  ? facts.goneOne
                  : facts.goneWithoutLimit,
                {
                  card: titleOf(campaign, fact.cards[0] ?? ""),
                },
              )
            : fill(facts.gone, { count: String(count) }),
        value: fill(facts.change, { before, after }),
        card: fact.cards[0] ?? null,
      };
    }
    case "again":
      return {
        icon: "warning",
        colour: "text-symptom",
        line: fill(facts.again, { card: titleOf(campaign, fact.card) }),
        value: clockText(fact.at),
        card: fact.card,
      };
    default:
      return {
        icon: "symptom",
        colour: "text-symptom",
        line: fill(facts.new, { card: titleOf(campaign, fact.card) }),
        value: amountText(fact.amount),
        card: fact.card,
      };
  }
}

type Props = {
  campaign: CampaignBoard;
  work: Work;
  /** Which decision is open. */
  chosen: string | null;
  /** Opened with a key, so it takes the focus. */
  byKey: boolean;
  onChoose: (asked: Asked) => void;
  onDecide: (asked: Asked, accepted: boolean) => void;
  onRest: () => void;
  onStart: () => void;
  onStop: (job: Job) => void;
  /** Null where only single steps can be taken back. */
  onTakeBack: (() => void) | null;
  onOpen: (card: string) => void;
  /** Null for the whole board. */
  onGoTo: (card: string | null) => void;
  onClose: () => void;
};

export function ReconcilePanel({ campaign, work, chosen, onClose, ...props }: Props) {
  const { byKey, onChoose, onDecide, onRest, onStart, onStop, onTakeBack, onOpen, onGoTo } = props;
  const panel = useRef<HTMLElement>(null);
  const { news, reconciled, jobs } = work;
  const job = jobs.find(({ request, result }) => request.kind === "reconcile" && result === null);
  // Its next step waits for an AI, so nothing happens now.
  const steps = (job && isWorking(job) ? job.steps : job?.steps.slice(0, -1)) ?? [];
  const { all, statusOf, waiting } = decisionsOf(campaign, work);
  const left = waiting.length;
  const isUnseen = !jobs.some(
    ({ request }) => request.kind === "reconcile" && request.status === "done",
  );
  const undone = isUndone(campaign, work);
  const isNews = news.length > 0 && !isBusy(job, work);
  const count = (status: string) => String(all.filter((one) => statusOf(one) === status).length);
  const onOpened = useEffectEvent(() => {
    if (byKey) panel.current?.focus({ preventScroll: true });
  });
  useEffect(() => {
    onOpened();
  }, []);
  // What was pressed goes away with its decision, and the next one opens.
  useEffect(() => {
    if (document.activeElement === document.body) panel.current?.focus({ preventScroll: true });
  });

  let title: string = words.title;
  let line = left === 1 ? words.needOne : fill(words.needMany, { count: String(left) });
  if (job && !reconciled) {
    title = words.running;
    line = words.keepWorking;
  } else if (isNews) {
    title = news.length === 1 ? words.newRun : fill(words.newRuns, { count: String(news.length) });
    line = words.newFrom;
  } else if (!reconciled) {
    title = words.upToDate;
    line = words.nothing;
  } else if (job && isWorking(job)) line = words.looking;
  else if (undone) line = words.undone;
  else if (job) line = words.waiting;
  else if (all.length === 0) {
    // Those of the AI are beside the board, not here.
    const others = waitingOf(campaign, []).length;
    const asked = others > 0 ? fill(words.othersAsked, { count: String(others) }) : null;
    line = isUnseen ? words.noAi : (asked ?? words.nothingAsked);
  } else if (left === 0) {
    title = words.decided;
    line = fill(words.summary, { yes: count("accepted"), no: count("denied") });
  }
  return (
    <SidePanel
      ref={panel}
      close={words.close}
      onClose={onClose}
      title={title}
      top={
        <span aria-hidden="true" className="title min-w-0 text-2xl wrap-anywhere text-ink">
          {title}
        </span>
      }
      head={<p className="border-b border-border-soft pb-3 text-lg text-ink-muted">{line}</p>}
    >
      <div className="relative min-h-0 flex-1 overflow-y-auto overscroll-contain px-5 pt-4 pb-10">
        {job ? (
          <div className="mb-6">
            <ol className="grid gap-1.5">
              {steps.map((step, index) => {
                const isNow = isWorking(job) && index === steps.length - 1;
                return (
                  <li
                    key={step}
                    className={`flex items-center gap-2 ${isNow ? "text-info" : "text-ink-muted"}`}
                  >
                    <Icon name={isNow ? "eye" : "check"} />
                    {step}
                  </li>
                );
              })}
            </ol>
            <div className="mt-4">
              <Button
                onClick={() => {
                  onStop(job);
                }}
              >
                {text.board.ai.stop}
              </Button>
            </div>
          </div>
        ) : null}
        {isNews ? (
          <>
            <p className="mb-4">{words.how}</p>
            <div className="mb-6 grid">
              <Button look="main" size="l" onClick={onStart}>
                {words.name}
              </Button>
            </div>
            <PanelPart title={words.runs}>
              <ul>
                {news.map((run) => (
                  <li
                    key={run.id}
                    className="flex items-center gap-2 border-t border-border-soft py-2 wrap-anywhere"
                  >
                    <Icon name="runs" />
                    {runName(run)}
                  </li>
                ))}
              </ul>
            </PanelPart>
          </>
        ) : null}
        {reconciled ? (
          <PanelPart title={words.added}>
            <ul>
              {reconciled.facts.map((fact) => {
                const look = factLook(campaign, fact);
                return (
                  <li key={fact.type + look.line} className="border-t border-border-soft">
                    <button
                      type="button"
                      onClick={() => {
                        onGoTo(look.card);
                      }}
                      className="flex w-full cursor-pointer items-center gap-2 px-1.5 py-2 text-left hover:tint-hover"
                    >
                      <span className={look.colour}>
                        <Icon name={look.icon} />
                      </span>
                      <span className="min-w-0 flex-1 wrap-anywhere">{look.line}</span>
                      <span className={`flex-none tabular-nums ${look.colour}`}>{look.value}</span>
                    </button>
                  </li>
                );
              })}
            </ul>
          </PanelPart>
        ) : null}
        {all.length > 0 ? (
          <PanelPart title={words.yourCall}>
            <ul className="-mx-3">
              {all.map((asked) => {
                const status = statusOf(asked);
                return (
                  <Decision
                    key={asked.id}
                    asked={asked}
                    status={status}
                    open={asked.id === chosen && status === "pending"}
                    onChoose={() => {
                      onChoose(asked);
                    }}
                    onDecide={(accepted) => {
                      onDecide(asked, accepted);
                    }}
                    onOpen={() => {
                      if (asked.card) onOpen(asked.card);
                    }}
                  />
                );
              })}
            </ul>
          </PanelPart>
        ) : null}
        {left > 1 ? (
          <div className="mb-3 grid">
            <Button size="l" onClick={onRest}>
              {fill(words.rest, {
                count: String(waiting.filter(({ stale }) => !stale).length),
              })}
            </Button>
          </div>
        ) : null}
        {reconciled ? (
          <div className="flex flex-wrap gap-2">
            {all.length > 0 && left === 0 && !job && !undone ? (
              <Button
                look="main"
                onClick={() => {
                  onGoTo(null);
                }}
              >
                {words.whole}
              </Button>
            ) : null}
            {(undone || (all.length === 0 && isUnseen && !job)) && !isNews ? (
              <Button look="main" onClick={onStart}>
                {undone ? words.bringAgain : words.look}
              </Button>
            ) : null}
            {onTakeBack ? <Button onClick={onTakeBack}>{words.takeBack}</Button> : null}
          </div>
        ) : null}
      </div>
    </SidePanel>
  );
}

type DecisionProps = {
  asked: Asked;
  status: ProposalStatus;
  open: boolean;
  onChoose: () => void;
  onDecide: (accepted: boolean) => void;
  onOpen: () => void;
};

function Decision({ asked, status, open, onChoose, onDecide, onOpen }: DecisionProps) {
  const { what, title, why, change, stale } = asked;
  const row = useRef<HTMLLIElement>(null);
  const { review } = text.board;
  useEffect(() => {
    if (open) row.current?.scrollIntoView({ block: "nearest" });
  }, [open]);
  return (
    <li
      ref={row}
      className={`rounded-m px-3 ${open ? "bg-surface-selected py-2 text-on-selected" : ""}`}
    >
      <button
        type="button"
        aria-expanded={open}
        onClick={onChoose}
        className={`flex w-full cursor-pointer items-baseline gap-3 py-2 text-left ${open ? "" : "border-t border-border-soft hover:tint-hover"}`}
      >
        <span className={`w-20 flex-none text-sm font-medium ${COLOURS[what]}`}>
          {words.kinds[what]}
        </span>
        <span className="min-w-0 flex-1 font-semibold wrap-anywhere">{title}</span>
        {status === "pending" ? null : (
          <span
            className={`flex flex-none items-center gap-1 text-sm font-medium ${status === "accepted" ? "text-good" : "text-ink-muted"}`}
          >
            <Icon name={status === "accepted" ? "check" : "close"} size={13} />
            {status === "accepted" ? words.yes : status === "denied" ? words.no : words.withdrawn}
          </span>
        )}
      </button>
      {open ? (
        <div className="grid gap-3 pb-1">
          <p className="wrap-anywhere">{why}</p>
          {change ? <BeforeAfter {...change} becomes={words.becomes} /> : null}
          {stale ? <p className="text-symptom">{review.stale}</p> : null}
          <div className="flex flex-wrap gap-2">
            {stale ? null : (
              <Button
                look="main"
                onClick={() => {
                  onDecide(true);
                }}
              >
                {review.accept}
                <KeyHint>A</KeyHint>
              </Button>
            )}
            <Button
              onClick={() => {
                onDecide(false);
              }}
            >
              {review.deny}
              <KeyHint>D</KeyHint>
            </Button>
            {asked.card ? <Button onClick={onOpen}>{review.open}</Button> : null}
          </div>
        </div>
      ) : null}
    </li>
  );
}
