import { Toggle } from "@base-ui/react/toggle";
import { ToggleGroup } from "@base-ui/react/toggle-group";

import type { Option } from "./Choice";

type Props = {
  label: string;
  options: readonly Option[];
  chosen: string;
  onChoose: (value: string) => void;
};

/** Buttons where exactly one is on. They go on in the next line, so all of them are in sight. */
export function PickOne({ label, options, chosen, onChoose }: Props) {
  return (
    <ToggleGroup
      aria-label={label}
      value={[chosen]}
      onValueChange={([value]) => {
        // Pressing the one that is on would turn it off.
        if (value !== undefined) onChoose(value);
      }}
      className="flex flex-wrap gap-1.5"
    >
      {options.map(({ value, name }) => (
        <Toggle
          key={value}
          value={value}
          className="min-h-(--control-s) max-w-full cursor-pointer truncate rounded-m border border-border-control px-3 font-medium transition-colors duration-(--speed-fast) hover:tint-hover aria-pressed:border-action aria-pressed:bg-action aria-pressed:text-on-action"
        >
          {name}
        </Toggle>
      ))}
    </ToggleGroup>
  );
}
