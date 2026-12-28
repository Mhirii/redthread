import { Switch } from "@base-ui/react/switch";
import { useId } from "react";

type Props = {
  /** Names the thing when it is on. */
  label: string;
  hint: string;
  on: boolean;
  onChange: (on: boolean) => void;
  disabled?: boolean;
};

/** One setting, on or off, right away. */
export function Toggle({ label, hint, on, onChange, disabled = false }: Props) {
  const id = useId();
  const nameId = `${id}-name`;
  const hintId = `${id}-hint`;
  return (
    <label
      htmlFor={id}
      className="flex min-w-0 cursor-pointer items-start gap-3 has-data-disabled:cursor-not-allowed"
    >
      <Switch.Root
        id={id}
        checked={on}
        onCheckedChange={onChange}
        disabled={disabled}
        aria-labelledby={nameId}
        aria-describedby={hintId}
        className="flex h-6 w-10 flex-none items-center rounded-full border border-border-field bg-surface-field p-1 transition-colors duration-(--speed-fast) data-checked:border-ink data-checked:bg-ink data-disabled:opacity-45"
      >
        <Switch.Thumb className="size-4 rounded-full bg-ink-muted transition-transform duration-(--speed-fast) data-checked:translate-x-3.5 data-checked:bg-surface-panel" />
      </Switch.Root>
      <span>
        <span id={nameId} className="font-medium">
          {label}
        </span>
        <span id={hintId} className="block text-sm text-ink-muted">
          {hint}
        </span>
      </span>
    </label>
  );
}
