/* What the opened card asks: a yes or no, an answer, or something of the AI. */
import { useRef, useState } from "react";

import type { Job } from "../api/board";
import { text } from "../text/en";
import { Button } from "../ui/Button";
import { Icon } from "../ui/Icon";
import { Busy } from "../ui/Progress";
import { TextField } from "../ui/TextField";
import { isWorking } from "./jobs";

const words = text.board.panel;

/** Someone may know it, and then nobody has to look for it. */
export function Answer({ answer, onSave }: { answer: string; onSave: (answer: string) => void }) {
  const { question } = words;
  const [typed, setTyped] = useState<string | null>(null);
  const [known, setKnown] = useState(answer);
  if (known !== answer) {
    setKnown(answer);
    // Saved. Anything else is still being written, so a new answer from someone else waits.
    if (typed?.trim() === answer) setTyped(null);
  }
  const shown = typed ?? answer;
  const [missing, setMissing] = useState(false);
  const form = useRef<HTMLFormElement>(null);
  const save = () => {
    const given = shown.trim();
    if (given && given === answer) return;
    setMissing(!given);
    if (given) onSave(given);
    else form.current?.querySelector("textarea")?.focus();
  };
  return (
    <form
      ref={form}
      onSubmit={(event) => {
        event.preventDefault();
        save();
      }}
      className="mt-3 grid gap-2"
    >
      <TextField
        label={answer ? question.given : question.yours}
        hint={question.hint}
        lines={2}
        value={shown}
        error={missing ? question.missing : null}
        onChange={(event) => {
          setTyped(event.target.value);
        }}
        onKeyDown={(event) => {
          if (event.key !== "Enter" || !(event.ctrlKey || event.metaKey)) return;
          event.preventDefault();
          save();
        }}
      />
      <div>
        <Button type="submit" look="main">
          {question.save}
        </Button>
      </div>
    </form>
  );
}

type SuggestedProps = { stale: boolean; onDecide: (accepted: boolean) => void };

/** The same three answers as while reviewing. Later is to close it. */
export function Suggested({ stale, onDecide }: SuggestedProps) {
  const { review } = text.board;
  return (
    <div className="mt-3 grid gap-2">
      {stale ? <p className="text-symptom">{review.stale}</p> : null}
      <div className="flex gap-2">
        {stale ? null : (
          <Button
            look="main"
            data-decision=""
            onClick={() => {
              onDecide(true);
            }}
          >
            {review.accept}
          </Button>
        )}
        <Button
          onClick={() => {
            onDecide(false);
          }}
        >
          {review.deny}
        </Button>
      </div>
    </div>
  );
}

type AskProps = {
  /** What the AI does with this card, or null. */
  job: Job | null;
  onRecheck: () => void;
  onAsk: () => void;
  onStop: (job: Job) => void;
};

/** What the AI can do for this card. */
export function AskTheAi({ job, onRecheck, onAsk, onStop }: AskProps) {
  const { ai } = text.board;
  return (
    <div className="mt-3 flex flex-wrap items-center gap-2">
      {job && isWorking(job) ? <Busy>{job.steps.at(-1) ?? ""}</Busy> : null}
      {job && !isWorking(job) ? <span className="text-ink-muted">{ai.waits}</span> : null}
      {/* One button, so that it keeps the focus while it changes. */}
      <Button
        onClick={() => {
          if (job) onStop(job);
          else onRecheck();
        }}
      >
        {job ? null : <Icon name="robot" />}
        {job ? ai.stop : words.recheck}
      </Button>
      <Button onClick={onAsk}>{words.ask}</Button>
    </div>
  );
}
