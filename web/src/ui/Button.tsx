import { Button as BaseButton } from "@base-ui/react/button";
import type { ComponentProps } from "react";

import { type ButtonLook, buttonLook, type ButtonSize } from "./buttonLook";

type Props = Omit<ComponentProps<"button">, "ref"> & {
  look?: ButtonLook;
  size?: ButtonSize;
  /** Its work is going on. It keeps the focus and its width, and pressing it does nothing. */
  working?: boolean;
};

export function Button({
  look = "plain",
  size = "m",
  type = "button",
  working = false,
  disabled = false,
  children,
  ...props
}: Props) {
  return (
    <BaseButton
      type={type}
      disabled={disabled || working}
      focusableWhenDisabled={working}
      aria-busy={working || undefined}
      className={`${buttonLook(look, size)} aria-busy:pointer-events-none aria-busy:cursor-default ${disabled ? "cursor-not-allowed faded" : "cursor-pointer"}`}
      {...props}
    >
      {/* Work that ends quickly never shows the spinner. */}
      <span
        className={`inline-flex items-center gap-2 ${working ? "opacity-0 transition-opacity delay-(--speed-wait) duration-(--speed-fast)" : ""}`}
      >
        {children}
      </span>
      {working ? (
        <span className="absolute size-3.5 spinning rounded-full border-2 border-current border-r-transparent opacity-100 transition-opacity delay-(--speed-wait) duration-(--speed-fast) starting:opacity-0" />
      ) : null}
    </BaseButton>
  );
}
