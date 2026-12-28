/* What a new run changed: what is on the board already, and what a person decides. */
import { useEffect, useEffectEvent, useRef } from "react";

import type { CampaignBoard, Fact, Job, Work } from "../api/board";
import type { ProposalStatus } from "../generated/board/ProposalStatus";
import { fill, text } from "../text/en";
import { BeforeAfter } from "../ui/BeforeAfter";
import { Button } from "../ui/Button";
import { Icon, type IconName } from "../ui/Icon";
import { KeyHint } from "../ui/KeyHint";
import { ProgressBar } from "../ui/Progress";
import { PanelPart, SidePanel } from "../ui/SidePanel";
import { amountText } from "./amounts";
import { titleOf } from "./detail";
import { decisionsOf, isWorking } from "./jobs";
import { clockText } from "./look";
import type { Asked } from "./proposals";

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
        line: count === 1 ? facts.goneOne : fill(facts.gone, { count: String(count) }),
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
  onTakeBack: () => void;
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
  } else if (news) {
    title = fill(words.newFiles, { count: String(news.files.length) });
    line = fill(words.newFrom, { run: news.run });
  } else if (!reconciled) {
    title = words.upToDate;
    line = words.nothing;
  } else if (job) line = isWorking(job) ? words.looking : words.waiting;
  else if (all.length === 0) line = words.noAi;
  else if (left === 0) {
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
            <ProgressBar
              label={words.progress}
              percent={Math.round(((job.steps.length - 1) / job.all) * 100)}
            />
            <ol className="mt-4 grid gap-1.5">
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
        {news && !job ? (
          <>
            <p className="mb-4">{words.how}</p>
            <div className="mb-6 grid">
              <Button look="main" size="l" onClick={onStart}>
                {words.name}
              </Button>
            </div>
            <PanelPart title={words.files}>
              <ul>
                {news.files.map((file) => (
                  <li
                    key={file}
                    className="flex items-center gap-2 border-t border-border-soft py-2 wrap-anywhere"
                  >
                    <Icon name="file" />
                    {file}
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
            {all.length > 0 && left === 0 && !job ? (
              <Button
                look="main"
                onClick={() => {
                  onGoTo(null);
                }}
              >
                {words.whole}
              </Button>
            ) : null}
            {all.length === 0 && !job ? (
              <Button look="main" onClick={onStart}>
                {words.look}
              </Button>
            ) : null}
            <Button onClick={onTakeBack}>{words.takeBack}</Button>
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
