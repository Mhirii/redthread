import { useMutation } from "@tanstack/react-query";
import { useEffect, useRef, useState } from "react";

import type { Limits } from "../generated/analysis/Limits";
import type { Slas } from "../generated/analysis/Slas";
import type { ReadSla } from "../generated/ReadSla";
import { fill, text } from "../text/en";
import { amount } from "../text/size";
import { Button } from "./Button";
import { ChooseFiles } from "./DropArea";
import { FIELDS, inputName, NO_LIMITS, slasIn, written, type Wrong } from "./limitFields";
import { ErrorNotice, Notice } from "./Notice";
import { TextField } from "./TextField";

const words = text.results.sla;

type Fields = {
  row: number | "all";
  limits: Limits;
  guess: string | undefined;
  wrong: ReadonlyMap<string, Wrong>;
};

const errorOf = (wrong: Fields["wrong"], input: string) => {
  const why = wrong.get(input);
  return why ? words.wrong[why] : null;
};

function LimitFields({ row, limits, guess, wrong }: Fields) {
  const values = written(limits);
  return (
    <div className="grid items-start gap-3 sm:grid-cols-2">
      {FIELDS.map((field) => (
        <TextField
          key={field}
          label={words.fields[field]}
          name={inputName(row, field)}
          autoComplete="off"
          defaultValue={values[field]}
          {...(field === "others" ? { hint: words.othersHint } : { inputMode: "decimal" as const })}
          {...(guess !== undefined && values[field] ? { guess } : {})}
          error={errorOf(wrong, inputName(row, field))}
        />
      ))}
    </div>
  );
}

type OwnMore = Pick<Fields, "guess" | "wrong">;
type Own = { row: number; name: string; limits: Limits; added: boolean };

function OwnLimits({ own, onRemove, ...more }: { own: Own; onRemove: () => void } & OwnMore) {
  const { row, name, limits, added } = own;
  const group = useRef<HTMLFieldSetElement>(null);
  useEffect(() => {
    if (added) group.current?.querySelector("input")?.focus();
  }, [added]);
  return (
    <fieldset
      ref={group}
      aria-label={name || words.newAction}
      className="flex min-w-0 flex-col gap-3 border-t border-border-soft pt-4"
    >
      <TextField
        label={words.action}
        name={inputName(row, "name")}
        autoComplete="off"
        defaultValue={name}
        error={errorOf(more.wrong, inputName(row, "name"))}
      />
      <p className="text-ink-muted">{words.ownHint}</p>
      <LimitFields row={row} limits={limits} {...more} />
      <div>
        <Button size="s" onClick={onRemove}>
          {words.remove}
        </Button>
      </div>
    </fieldset>
  );
}
const ownIn = ({ overrides }: Slas): Own[] =>
  Object.entries(overrides).map(([name, limits], row) => ({ row, name, limits, added: false }));

type Props = {
  /** What stands in the fields: the SLA there is, or the one of the project's last campaign. */
  from: Slas | null;
  guess?: string;
  saving: boolean;
  onSave: (sla: Slas) => void;
  /** Turns a YAML file into limits. */
  onRead?: (yaml: string) => Promise<ReadSla>;
  /** Only when it was opened with a button, which is gone then. */
  onCancel?: () => void;
};

export function SlaForm({ from, guess, saving, onSave, onRead, onCancel }: Props) {
  const form = useRef<HTMLFormElement>(null);
  const add = useRef<HTMLDivElement>(null);
  const [all, setAll] = useState(from?.default ?? NO_LIMITS);
  const [own, setOwn] = useState(() => (from ? ownIn(from) : []));
  // Counts the files that filled the fields, which start anew each time.
  const [filled, setFilled] = useState(0);
  const [wrong, setWrong] = useState<ReadonlyMap<string, Wrong>>(new Map());
  const read = useMutation({
    mutationFn: async (file: File) => onRead?.(await file.text()),
    onSuccess: (found) => {
      if (found?.code !== "read") return;
      setAll(found.rules.default);
      setOwn(ownIn(found.rules));
      setFilled(filled + 1);
      setWrong(new Map());
    },
  });
  const refused = read.data && read.data.code !== "read" ? read.data : null;
  const more = { guess: filled === 0 ? guess : undefined, wrong };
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
        const rows = own.map(({ row }) => row);
        const typed = slasIn(new FormData(event.currentTarget), rows);
        setWrong(typed.wrong);
        const [first] = typed.wrong.keys();
        if (first === undefined) onSave(typed.slas);
        else event.currentTarget.querySelector<HTMLElement>(`[name="${first}"]`)?.focus();
      }}
    >
      <fieldset key={`all ${filled}`} className="min-w-0">
        <legend className="mb-2 font-semibold">{words.all}</legend>
        <LimitFields row="all" limits={all} {...more} />
      </fieldset>
      {own.map((one) => (
        <OwnLimits
          key={`${one.row} ${filled}`}
          own={one}
          onRemove={() => {
            // This button goes away.
            add.current?.querySelector("button")?.focus();
            setOwn(own.filter(({ row }) => row !== one.row));
          }}
          {...more}
        />
      ))}
      <div ref={add} className="flex flex-wrap gap-2">
        <Button
          size="s"
          onClick={() => {
            const row = Math.max(-1, ...own.map((one) => one.row)) + 1;
            setOwn([...own, { row, name: "", limits: NO_LIMITS, added: true }]);
          }}
        >
          {words.addAction}
        </Button>
        {onRead ? (
          <ChooseFiles
            size="s"
            one
            onFiles={([file]) => {
              if (file) read.mutate(file);
            }}
          >
            {words.file}
          </ChooseFiles>
        ) : null}
      </div>
      <ErrorNotice error={read.error} />
      {refused ? (
        <Notice
          tone="stopped"
          title={fill(words.refused[refused.code], {
            line: "line" in refused ? amount(refused.line) : "",
            name: "name" in refused ? refused.name : "",
          })}
        >
          {words.unchanged}
        </Notice>
      ) : null}
      {read.data?.code === "read" ? <Notice tone="news" title={words.filled} /> : null}
      <div className="flex gap-2">
        <Button type="submit" look="main" working={saving}>
          {words.save}
        </Button>
        {onCancel ? <Button onClick={onCancel}>{words.cancel}</Button> : null}
      </div>
    </form>
  );
}
