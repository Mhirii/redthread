import { Button as BaseButton } from "@base-ui/react/button";
import type { ComponentProps } from "react";

import { Icon, type IconName } from "./Icon";
import { Tooltip } from "./Tooltip";

type Props = Omit<ComponentProps<"button">, "ref" | "children" | "aria-label"> & {
  icon: IconName;
  /** The verb a button with words would use. */
  label: string;
};

export function IconButton({ icon, label, ...props }: Props) {
  return (
    <Tooltip words={label}>
      <BaseButton
        aria-label={label}
        className="inline-grid size-(--control-m) cursor-pointer place-items-center rounded-m enabled:hover:tint-hover enabled:active:tint-press disabled:cursor-not-allowed disabled:faded"
        {...props}
      >
        <Icon name={icon} size={18} />
      </BaseButton>
    </Tooltip>
  );
}
