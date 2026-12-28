import { Checkbox as Box } from "@base-ui/react/checkbox";
import { useId } from "react";

import { Icon } from "./Icon";

type Props = {
  label: string;
  /** Also says why it can't be ticked. */
  hint?: string;
  ticked: boolean;
  onChange: (ticked: boolean, box: HTMLElement) => void;
  disabled?: boolean;
};

/** One of several things that can be on or off. The whole row can be pressed. */
export function Checkbox({ label, hint, ticked, onChange, disabled }: Props) {
  const id = useId();
  const box = `${id}-box`;
  return (
    <label
      htmlFor={id}
      className="flex min-w-0 cursor-pointer items-start gap-2 py-2.5 has-data-disabled:cursor-not-allowed"
    >
      <Box.Root
        id={id}
        data-box={box}
        checked={ticked}
        disabled={disabled}
        aria-labelledby={`${id}-name`}
        aria-describedby={hint ? `${id}-hint` : undefined}
        onCheckedChange={(next) => {
          const own = document.querySelector<HTMLElement>(`[data-box="${CSS.escape(box)}"]`);
          if (own) onChange(next, own);
        }}
        className="mt-0.5 grid size-4.5 flex-none place-items-center rounded-s border border-border-field bg-surface-field data-checked:border-action data-checked:bg-action data-checked:text-on-action data-disabled:opacity-45"
      >
        <Box.Indicator className="grid">
          <Icon name="check" size={13} />
        </Box.Indicator>
      </Box.Root>
      <span className="min-w-0 wrap-anywhere">
        <span id={`${id}-name`}>{label}</span>
        {hint ? (
          <span id={`${id}-hint`} className="block text-sm text-ink-muted">
            {hint}
          </span>
        ) : null}
      </span>
    </label>
  );
}
