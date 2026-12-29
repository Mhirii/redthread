import { useMutation } from "@tanstack/react-query";
import { type ReactNode, useEffect, useRef, useState } from "react";

import type { Limits } from "../generated/analysis/Limits";
import type { Slas } from "../generated/analysis/Slas";
import type { ReadSla } from "../generated/ReadSla";
import { fill, text } from "../text/en";
import { exactShare, exactTime } from "./against";
import { boxLook } from "./box";
import { Button } from "./Button";
import { ErrorNotice } from "./Notice";
import { SlaForm } from "./SlaForm";

const words = text.results.sla;

/** Empty without a limit. */
function allowed({ average, percentiles, error_rate: failed }: Limits): string {
  return [
    ...(average === null ? [] : [fill(words.allowed.average, { limit: exactTime(average) })]),
    ...Object.entries(percentiles).map(([percent, millis]) =>
      fill(words.allowed.percentile, { percent, limit: exactTime(millis) }),
    ),
    ...(failed === null ? [] : [fill(words.allowed.failed, { limit: exactShare(failed) })]),
  ].join(", ");
}

type Props = {
  sla: Slas | null;
  /** From the project's last campaign, to confirm or to change. */
  last?: { campaign: string; sla: Slas };
  /** The form stays until this is done. */
  onChange: (sla: Slas) => unknown;
  onRead?: (yaml: string) => Promise<ReadSla>;
  /** Only says what is allowed, and is a box while someone changes it. */
  short?: boolean;
  /** How a run compares with it. */
  children?: ReactNode;
};

/** What a campaign allows. It is asked once, and counts for all its runs. */
export function SlaBox({ sla, last, onChange, onRead, short = false, children }: Props) {
  const title = useRef<HTMLHeadingElement>(null);
  const [changing, setChanging] = useState(false);
  // The button that was pressed goes away with the form, and the box may turn into a line.
  const [closed, setClosed] = useState(0);
  useEffect(() => {
    if (closed > 0) title.current?.focus();
  }, [closed]);
  const close = () => {
    setChanging(false);
    setClosed((times) => times + 1);
  };
  const save = useMutation({
    mutationFn: async (next: Slas) => {
      await onChange(next);
    },
    onSuccess: close,
  });
  const all = sla ? allowed(sla.default) : "";
  const change = (
    <Button
      size="s"
      aria-label={words.changeSla}
      onClick={() => {
        setChanging(true);
      }}
    >
      {words.change}
    </Button>
  );
  const rules = sla ? (
    <>
      {all ? <p>{fill(words.allowedAll, { limits: all })}</p> : null}
      {Object.entries(sla.overrides).map(([name, limits]) => (
        <p key={name}>{fill(words.own, { name, limits: allowed(limits) })}</p>
      ))}
    </>
  ) : null;
  if (short && sla && !changing) {
    return (
      <section
        aria-labelledby="sla"
        className="flex flex-wrap items-center gap-x-4 gap-y-2 wrap-anywhere on-board"
      >
        <h2 ref={title} id="sla" tabIndex={-1} className="font-semibold outline-none">
          {words.title}
        </h2>
        {rules}
        {change}
      </section>
    );
  }
  return (
    <section aria-labelledby="sla" className={`flex flex-col gap-3 ${boxLook}`}>
      <div className="flex items-center justify-between gap-3">
        <h2 ref={title} id="sla" tabIndex={-1} className="title text-xl outline-none">
          {words.title}
        </h2>
        {sla && !changing ? change : null}
      </div>
      <p className="text-sm text-ink-muted">
        {sla ? words.fromCampaign : last ? fill(words.confirm, { name: last.campaign }) : words.ask}
      </p>
      {sla && !changing ? (
        <div className="wrap-anywhere">{rules}</div>
      ) : (
        <SlaForm
          from={sla ?? last?.sla ?? null}
          {...(!sla && last ? { guess: words.guess } : {})}
          saving={save.isPending}
          onSave={save.mutate}
          {...(onRead ? { onRead } : {})}
          {...(sla ? { onCancel: close } : {})}
        />
      )}
      <ErrorNotice error={save.error} />
      {children}
    </section>
  );
}
