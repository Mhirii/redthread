import { Toggle } from "@base-ui/react/toggle";
import { ToggleGroup } from "@base-ui/react/toggle-group";
import { useEffect, useRef } from "react";

export type Option = { value: string; name: string };

type Props = {
  label: string;
  options: readonly Option[];
  chosen: string;
  onChoose: (value: string) => void;
};

/** Buttons in a row, where exactly one is on. They scroll when there is no room. */
export function Choice({ label, options, chosen, onChoose }: Props) {
  const row = useRef<HTMLDivElement>(null);
  // It may have been chosen elsewhere, such as in the address.
  useEffect(() => {
    const on = row.current?.querySelector(`[data-value="${CSS.escape(chosen)}"]`);
    on?.scrollIntoView({ block: "nearest", inline: "nearest" });
  }, [chosen]);
  return (
    <ToggleGroup
      ref={row}
      aria-label={label}
      value={[chosen]}
      onValueChange={([value]) => {
        // Pressing the one that is on would turn it off.
        if (value !== undefined) onChoose(value);
      }}
      className="scroll-row flex min-w-0 gap-0.5 p-1 pr-6"
    >
      {options.map(({ value, name }) => (
        <Toggle
          key={value}
          value={value}
          data-value={value}
          // Chrome leaves one that is half in view where it is.
          onFocus={(event) => {
            event.currentTarget.scrollIntoView({ block: "nearest", inline: "nearest" });
          }}
          className="min-h-(--control-s) max-w-50 flex-none cursor-pointer truncate rounded-m px-3 text-on-bar-muted transition-colors duration-(--speed-fast) hover:tint-hover aria-pressed:bg-surface-selected aria-pressed:font-semibold aria-pressed:text-on-selected"
        >
          {name}
        </Toggle>
      ))}
    </ToggleGroup>
  );
}
