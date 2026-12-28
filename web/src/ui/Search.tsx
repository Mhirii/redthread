import { Input } from "@base-ui/react/input";
import type { Ref } from "react";

type Props = {
  /** Says what it finds. */
  label: string;
  value: string;
  onType: (value: string) => void;
  /** Goes to the first match. */
  onEnter: () => void;
  /** Esc emptied it, and the focus goes elsewhere. */
  onLeave?: () => void;
  ref?: Ref<HTMLInputElement>;
};

export function Search({ label, value, onType, onEnter, onLeave, ref }: Props) {
  return (
    <Input
      ref={ref}
      type="search"
      aria-label={label}
      placeholder={label}
      value={value}
      onValueChange={onType}
      onKeyDown={(event) => {
        if (event.key === "Enter") onEnter();
        if (event.key === "Escape") {
          onType("");
          onLeave?.();
        }
      }}
      className="h-(--control-m) w-38 rounded-m border border-border-field bg-transparent px-3 text-on-bar placeholder:text-on-bar-muted placeholder:opacity-100"
    />
  );
}
