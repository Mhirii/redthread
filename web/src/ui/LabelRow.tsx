import type { ReactNode } from "react";

import { api } from "../api";
import type { ElementId } from "../generated/script/ElementId";
import { text } from "../text/en";
import { counted } from "../text/when";
import { Button } from "./Button";
import { ChooseStep } from "./ChooseStep";
import { ListRow } from "./List";
import { ErrorNotice } from "./Notice";
import { useScript } from "./ScriptContext";
import { useCorrect } from "./useCorrect";

/** A label of the results, and the step a person says it belongs to. */
export function LabelRow({
  label,
  detail,
  rows,
  chosen = false,
}: {
  label: string;
  detail: ReactNode;
  rows?: number;
  chosen?: boolean;
}) {
  const { run } = useScript();
  const correct = useCorrect();
  const say = (element: ElementId | null) => {
    correct.mutate(async () => api.chooseLabel(run, { label, element }));
  };
  return (
    <ListRow
      title={label || text.parsed.noLabel}
      detail={detail}
      end={
        <>
          {rows === undefined ? null : (
            <span className="text-sm text-ink-muted">{counted(text.parsed.rows, rows)}</span>
          )}
          {chosen ? (
            <Button
              size="s"
              working={correct.isWorking}
              onClick={() => {
                say(null);
              }}
            >
              {text.parsed.takeBack}
            </Button>
          ) : (
            <ChooseStep
              label={label}
              working={correct.isWorking}
              onChoose={({ element }) => {
                say(element.id);
              }}
            />
          )}
        </>
      }
      below={correct.error ? <ErrorNotice error={correct.error} /> : null}
    />
  );
}
