import { Toggle } from "@base-ui/react/toggle";
import { ToggleGroup } from "@base-ui/react/toggle-group";
import { useId } from "react";

import { Icon, type IconName } from "./Icon";

type Props<T extends string> = {
  label: string;
  options: readonly { value: T; name: string; icon: IconName }[];
  /** Null while nothing is. */
  chosen: T | null;
  onChoose: (value: T) => void;
};

/** One of a few in a form, all of them in sight. */
export function Pick<T extends string>({ label, options, chosen, onChoose }: Props<T>) {
  const id = useId();
  return (
    <div>
      <div id={id} className="mb-1 font-medium">
        {label}
      </div>
      <ToggleGroup
        aria-labelledby={id}
        value={chosen === null ? [] : [chosen]}
        onValueChange={([value]) => {
          const next = options.find((option) => option.value === value);
          if (next) onChoose(next.value);
        }}
        className="grid grid-cols-2 gap-1.5"
      >
        {options.map(({ value, name, icon }) => (
          <Toggle
            key={value}
            value={value}
            className="flex min-h-(--control-m) cursor-pointer items-center justify-center gap-2 rounded-m border border-border-control px-3 font-medium transition-colors duration-(--speed-fast) hover:tint-hover aria-pressed:border-action aria-pressed:bg-action aria-pressed:text-on-action"
          >
            <Icon name={icon} />
            {name}
          </Toggle>
        ))}
      </ToggleGroup>
    </div>
  );
}
