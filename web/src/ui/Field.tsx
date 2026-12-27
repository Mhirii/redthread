import { type ComponentProps, useId } from "react";

import { focusRing } from "./Button";

type Props = ComponentProps<"input"> & { label: string; hint?: string };

export function Field({ label, hint, ...input }: Props) {
  const id = useId();
  const hintId = `${id}-hint`;
  return (
    <div className="flex flex-col gap-1">
      <label htmlFor={id} className="text-sm font-medium">
        {label}
      </label>
      <input
        id={id}
        aria-describedby={hint ? hintId : undefined}
        className={`rounded-md border border-control-border bg-panel px-3 py-2 ${focusRing}`}
        {...input}
      />
      {hint ? (
        <p id={hintId} className="text-sm text-content-muted">
          {hint}
        </p>
      ) : null}
    </div>
  );
}
