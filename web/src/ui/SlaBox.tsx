import { useEffect, useRef, useState } from "react";

import type { Action, Sla } from "../api/results";
import { amountText } from "../board/amounts";
import { fill, text } from "../text/en";
import { amount } from "../text/size";
import { Bars } from "./Bars";
import { boxLook } from "./box";
import { Button } from "./Button";
import { against, typedNumber } from "./measured";
import { TextField } from "./TextField";

const words = text.results.sla;
const time = (millis: number) => amountText({ type: "time", millis });
/** Both in seconds, so that they can be compared at a glance. */
const seconds = (millis: number, digits: number) => amount(Number((millis / 1000).toFixed(digits)));
function inSeconds(value: number, limit: number) {
  const same = seconds(value, 1) === seconds(limit, 1) && value !== limit;
  const digits = same ? 2 : 1;
  return fill(words.of, { value: seconds(value, digits), limit: seconds(limit, digits) });
}
const percent = (share: number) => amountText({ type: "share", ratio: share * 1_000_000 });

const FIELDS = ["average", "p90", "failed"] as const;
type Field = (typeof FIELDS)[number];
/** Response times are typed in milliseconds, and errors as a percentage. */
const FACTOR = { average: 1, p90: 1, failed: 100 } as const;

function readField(field: Field, form: FormData): number | null {
  const typed = form.get(field);
  const value = typeof typed === "string" ? typedNumber(typed, field !== "failed") : null;
  if (value === null) return null;
  const right = field === "failed" ? value <= 100 : value > 0;
  return right ? value / FACTOR[field] : null;
}

type FormProps = {
  /** What stands in the fields: the SLA there is, or the one of the project's last campaign. */
  from: Sla | null;
  guess?: string;
  onSave: (sla: Sla) => void;
  /** Only when it was opened with a button, which is gone then. */
  onCancel?: () => void;
};

function SlaForm({ from, guess, onSave, onCancel }: FormProps) {
  const form = useRef<HTMLFormElement>(null);
  const [wrong, setWrong] = useState<readonly Field[]>([]);
  const opened = onCancel !== undefined;
  useEffect(() => {
    if (opened) form.current?.querySelector("input")?.focus();
  }, [opened]);
  return (
    <form
      ref={form}
      noValidate
      aria-label={words.title}
      className="flex flex-col gap-4"
      onSubmit={(event) => {
        event.preventDefault();
        const typed = new FormData(event.currentTarget);
        const [average, p90, failed] = FIELDS.map((field) => readField(field, typed));
        const missing = FIELDS.filter((field) => readField(field, typed) === null);
        setWrong(missing);
        const [first] = missing;
        if (first) event.currentTarget.querySelector<HTMLElement>(`[name="${first}"]`)?.focus();
        if (average == null || p90 == null || failed == null) return;
        onSave({ average, p90, failed });
      }}
    >
      <div className="grid items-start gap-3 sm:grid-cols-3">
        {FIELDS.map((field) => (
          <TextField
            key={field}
            label={words.fields[field]}
            name={field}
            inputMode="decimal"
            autoComplete="off"
            defaultValue={from ? String(Number((from[field] * FACTOR[field]).toFixed(3))) : ""}
            {...(guess === undefined ? {} : { guess })}
            error={wrong.includes(field) ? words.wrong[field] : null}
          />
        ))}
      </div>
      <div className="flex gap-2">
        <Button type="submit" look="main">
          {words.save}
        </Button>
        {onCancel ? <Button onClick={onCancel}>{words.cancel}</Button> : null}
      </div>
    </form>
  );
}

type Props = {
  sla: Sla | null;
  /** From the project's last campaign, to confirm or to change. */
  last?: { campaign: string; sla: Sla };
  actions: readonly Action[];
  onChange: (sla: Sla) => void;
};

/** What a campaign allows. It is asked once, with its first run, and counts for all of them. */
export function SlaBox({ sla, last, actions, onChange }: Props) {
  const title = useRef<HTMLHeadingElement>(null);
  const [changing, setChanging] = useState(false);
  const close = () => {
    setChanging(false);
    // The button that was pressed goes away with the form.
    title.current?.focus();
  };
  const longest = Math.max(1, ...actions.map(({ p90 }) => p90));
  const own = actions.filter((action) => action.own?.p90 !== undefined);
  return (
    <section aria-labelledby="sla" className={`flex flex-col gap-3 ${boxLook}`}>
      <div className="flex items-center justify-between gap-3">
        <h2 ref={title} id="sla" tabIndex={-1} className="title text-xl outline-none">
          {words.title}
        </h2>
        {sla && !changing ? (
          <Button
            size="s"
            aria-label={words.changeSla}
            onClick={() => {
              setChanging(true);
            }}
          >
            {words.change}
          </Button>
        ) : null}
      </div>
      <p className="text-sm text-ink-muted">
        {sla ? words.fromCampaign : last ? fill(words.confirm, { name: last.campaign }) : words.ask}
      </p>
      {sla && !changing ? (
        <p>
          {fill(words.allowed, {
            average: time(sla.average),
            p90: time(sla.p90),
            failed: percent(sla.failed),
          })}
          {own.map(({ name, own: limits }) => (
            <span key={name}>
              {" "}
              {fill(words.own, { name, limit: time(limits?.p90 ?? sla.p90) })}
            </span>
          ))}
        </p>
      ) : (
        <SlaForm
          from={sla ?? last?.sla ?? null}
          {...(!sla && last ? { guess: words.guess } : {})}
          onSave={(next) => {
            close();
            onChange(next);
          }}
          {...(sla ? { onCancel: close } : {})}
        />
      )}
      {sla ? (
        <Bars
          label={words.actions}
          overWords={words.over}
          bars={actions.map((action) => {
            const { limits, broken, over } = against(action, sla);
            // The bar shows the p90, so another broken limit is said beside the name.
            const others = [
              action.name,
              ...(broken.includes("average")
                ? [fill(words.brokenAverage, { average: time(action.average) })]
                : []),
              ...(broken.includes("failed")
                ? [fill(words.brokenFailed, { failed: percent(action.failed) })]
                : []),
            ];
            return {
              id: action.name,
              name: broken.includes("p90") ? action.name : others.join(", "),
              value: inSeconds(action.p90, limits.p90),
              share: action.p90 / longest,
              over,
            };
          })}
        />
      ) : null}
    </section>
  );
}
