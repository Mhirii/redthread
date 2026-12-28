import { Button as BaseButton } from "@base-ui/react/button";
import type { ComponentProps } from "react";

import { Icon, type IconName } from "./Icon";
import { Tooltip } from "./Tooltip";

type Props = Omit<ComponentProps<"button">, "ref" | "children" | "aria-label"> & {
  icon: IconName;
  /** The verb a button with words would use. */
  label: string;
  /** There is nothing for it to do now. It keeps the focus, in case there is again. */
  idle?: boolean;
};

export function IconButton({ icon, label, idle, ...props }: Props) {
  return (
    <Tooltip words={label}>
      <BaseButton
        aria-label={label}
        {...(idle === undefined ? {} : { disabled: idle, focusableWhenDisabled: true })}
        className="inline-grid size-(--control-m) cursor-pointer place-items-center rounded-m not-data-disabled:hover:tint-hover not-data-disabled:active:tint-press data-disabled:cursor-not-allowed data-disabled:faded"
        {...props}
      >
        <Icon name={icon} size={18} />
      </BaseButton>
    </Tooltip>
  );
}
