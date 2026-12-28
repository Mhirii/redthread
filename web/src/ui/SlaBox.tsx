import { useMutation } from "@tanstack/react-query";
import { type ReactNode, useRef, useState } from "react";

import { amountText } from "../board/amounts";
import type { Limits } from "../generated/analysis/Limits";
import type { Slas } from "../generated/analysis/Slas";
import type { ReadSla } from "../generated/ReadSla";
import { fill, text } from "../text/en";
import { boxLook } from "./box";
import { Button } from "./Button";
import { ErrorNotice } from "./Notice";
import { SlaForm } from "./SlaForm";

const words = text.results.sla;
const time = (millis: number) => amountText({ type: "time", millis });

/** Empty without a limit. */
function allowed({ average, percentiles, error_rate: failed }: Limits): string {
  return [
    ...(average === null ? [] : [fill(words.allowed.average, { limit: time(average) })]),
    ...Object.entries(percentiles).map(([percent, millis]) =>
      fill(words.allowed.percentile, { percent, limit: time(millis) }),
    ),
    ...(failed === null
      ? []
      : [fill(words.allowed.failed, { limit: amountText({ type: "share", ratio: failed }) })]),
  ].join(", ");
}

type Props = {
  sla: Slas | null;
  /** From the project's last campaign, to confirm or to change. */
  last?: { campaign: string; sla: Slas };
  /** The form stays until this is done. */
  onChange: (sla: Slas) => unknown;
  onRead?: (yaml: string) => Promise<ReadSla>;
  /** How a run compares with it. */
  children?: ReactNode;
};

/** What a campaign allows. It is asked once, and counts for all its runs. */
export function SlaBox({ sla, last, onChange, onRead, children }: Props) {
  const title = useRef<HTMLHeadingElement>(null);
  const [changing, setChanging] = useState(false);
  const close = () => {
    setChanging(false);
    // The button that was pressed goes away with the form.
    title.current?.focus();
  };
  const save = useMutation({
    mutationFn: async (next: Slas) => {
      await onChange(next);
    },
    onSuccess: close,
  });
  const all = sla ? allowed(sla.default) : "";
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
        <div className="wrap-anywhere">
          {all ? <p>{fill(words.allowedAll, { limits: all })}</p> : null}
          {Object.entries(sla.overrides).map(([name, limits]) => (
            <p key={name}>{fill(words.own, { name, limits: allowed(limits) })}</p>
          ))}
        </div>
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
