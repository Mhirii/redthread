/* What the user's AI is doing, and what it suggests. */
import { useEffect, useState } from "react";

import type { CampaignBoard, Job, Work } from "../api/board";
import { fill, text } from "../text/en";
import { when } from "../text/when";
import { WORK_LOOKS } from "../theme/times";
import { BarLink } from "../ui/BarLink";
import { Button } from "../ui/Button";
import { Icon } from "../ui/Icon";
import { PanelPart } from "../ui/SidePanel";
import { Tray } from "../ui/Tray";
import { doing, isWaiting, isWorking, jobName, withoutFiles } from "./jobs";

const words = text.board.ai;

/** Older ones are in the discussion of their card. */
const MOST_FINISHED = 4;

function buttonText(work: Work, suggestions: number): string {
  const busy = work.jobs.filter(isWorking).length;
  if (!work.connected) return words.none;
  if (busy > 0) return fill(words.working, { count: String(busy) });
  if (suggestions === 0) return words.idle;
  return suggestions === 1 ? words.one : fill(words.many, { count: String(suggestions) });
}

/** Goes on by itself, because the server only says something when there is news. */
function Seconds({ start }: { start: number }) {
  const [passed, setPassed] = useState(0);
  useEffect(() => {
    const opened = performance.now();
    const timer = setInterval(() => {
      setPassed(performance.now() - opened);
    }, WORK_LOOKS);
    return () => {
      clearInterval(timer);
    };
  }, []);
  return fill(words.seconds, { count: String(Math.max(0, Math.round((start + passed) / 1000))) });
}

type RowProps = {
  name: string;
  job: Job;
  /** The server's time. */
  now: number;
  onOpen: (() => void) | null;
  onStop: () => void;
};

function JobRow({ name, job, now, onOpen, onStop }: RowProps) {
  const { started, result } = job;
  const said = job.steps.length > 0 ? job.steps : [doing(job)];
  // It can say the same thing twice.
  const steps = said.map((step, index) => ({ id: `${index} ${step}`, step }));
  const failed = job.request.status === "failed";
  const label = "min-w-0 text-left font-semibold wrap-anywhere";
  return (
    <li className="border-t border-border-soft py-3">
      <div className="flex items-baseline justify-between gap-3">
        {onOpen ? (
          <button
            type="button"
            onClick={onOpen}
            className={`${label} cursor-pointer underline decoration-border-field underline-offset-3 hover:decoration-current`}
          >
            {name}
          </button>
        ) : (
          <span className={label}>{name}</span>
        )}
        {result === null ? (
          <span className="flex-none text-sm text-ink-muted tabular-nums">
            {started === null ? words.inLine : <Seconds key={now} start={now - started} />}
          </span>
        ) : null}
      </div>
      {result === null && started !== null ? (
        <ol className="mt-1">
          {steps.map(({ id, step }, index) => {
            const isNow = index === steps.length - 1;
            return (
              <li
                key={id}
                className={`flex items-start gap-2 text-sm wrap-anywhere ${isNow ? "text-info" : "text-ink-muted"}`}
              >
                <span className="mt-0.5">
                  <Icon name={isNow ? "eye" : "check"} size={13} />
                </span>
                {step}
              </li>
            );
          })}
        </ol>
      ) : null}
      {result === null ? (
        <div className="mt-2">
          <Button size="s" aria-label={fill(words.stopJob, { job: name })} onClick={onStop}>
            {words.stop}
          </Button>
        </div>
      ) : (
        <p className={`text-sm wrap-anywhere ${failed ? "text-cause" : "text-ink-muted"}`}>
          {failed ? fill(words.noAnswer, { reason: result }) : withoutFiles(result)}
        </p>
      )}
    </li>
  );
}

type Props = {
  campaign: CampaignBoard;
  work: Work;
  suggestions: number;
  within: () => Element | null;
  /** Null for the whole board. */
  onOpen: (card: string | null) => void;
  onStop: (job: Job) => void;
  onReview: () => void;
  /** Null where the AI can't be switched off from here. */
  onConnect: ((connected: boolean) => void) | null;
};

export function AiTray({ campaign, work, suggestions, within, ...props }: Props) {
  const { onOpen, onStop, onReview, onConnect } = props;
  const [open, setOpen] = useState(false);
  const { connected, listening, last_call: lastCall, jobs, at } = work;
  const busy = jobs.filter(isWaiting);
  // A Reconcile ends in its own panel.
  const finished = jobs.filter(({ result }) => Boolean(result)).slice(0, MOST_FINISHED);
  const rows = (some: readonly Job[]) =>
    some.map((job) => (
      <JobRow
        key={job.request.id}
        name={jobName(campaign, job)}
        job={job}
        now={at}
        onOpen={() => {
          setOpen(false);
          onOpen(job.request.target?.id ?? null);
        }}
        onStop={() => {
          onStop(job);
        }}
      />
    ));
  const line =
    suggestions === 0
      ? words.noneWaits
      : suggestions === 1
        ? words.oneWaits
        : fill(words.manyWait, { count: String(suggestions) });
  return (
    <Tray
      side="right"
      title={connected ? words.connected : words.notConnected}
      hint={connected ? words.how : words.without}
      close={words.close}
      open={open}
      onOpen={setOpen}
      within={within}
      content={
        <div className="-mx-1 mt-3 min-h-0 overflow-y-auto px-1">
          {listening ? (
            <p className="flex items-center gap-2 pb-3 text-info">
              <span className="size-2 flex-none rounded-full bg-info" />
              {words.listening}
            </p>
          ) : lastCall === null ? null : (
            <p className="pb-3 text-ink-muted">{fill(words.lastCall, { when: when(lastCall) })}</p>
          )}
          {busy.length > 0 ? (
            <ul aria-label={words.running}>{rows(busy)}</ul>
          ) : (
            <p className="border-t border-border-soft py-3 text-ink-muted">{words.nothing}</p>
          )}
          <PanelPart title={line}>
            {suggestions > 0 ? (
              <div className="grid">
                <Button
                  look="main"
                  size="l"
                  onClick={() => {
                    setOpen(false);
                    onReview();
                  }}
                >
                  {words.review}
                </Button>
              </div>
            ) : null}
          </PanelPart>
          {finished.length > 0 ? (
            <PanelPart title={words.finished}>
              <ul>{rows(finished)}</ul>
            </PanelPart>
          ) : null}
          {onConnect ? (
            <Button
              onClick={() => {
                onConnect(!connected);
              }}
            >
              {connected ? words.disconnect : words.connect}
            </Button>
          ) : connected ? null : (
            <BarLink to="/sessions">{words.setUp}</BarLink>
          )}
        </div>
      }
    >
      <Button>
        {connected && jobs.some(isWorking) ? (
          <span className="size-2 pulsing rounded-full bg-info" />
        ) : (
          <Icon name="robot" />
        )}
        {buttonText(work, suggestions)}
      </Button>
    </Tray>
  );
}
