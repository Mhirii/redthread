import { Button as BaseButton } from "@base-ui/react/button";
import type { ComponentProps } from "react";

const looks = {
  main: "border-action bg-action font-semibold text-on-action enabled:hover:action-hover enabled:active:action-press",
  plain: "border-border-control font-medium enabled:hover:tint-hover enabled:active:tint-press",
  quiet: "border-transparent font-medium enabled:hover:tint-hover enabled:active:tint-press",
  danger:
    "border-danger bg-danger font-semibold text-on-danger enabled:hover:danger-hover enabled:active:danger-press",
};
const sizes = {
  s: "min-h-(--control-s) px-3",
  m: "min-h-(--control-m) px-3",
  l: "min-h-(--control-l) px-6",
};

type Props = Omit<ComponentProps<"button">, "ref"> & {
  look?: keyof typeof looks;
  size?: keyof typeof sizes;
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
      className={`relative inline-flex items-center justify-center rounded-m border whitespace-nowrap transition-colors duration-(--speed-fast) aria-busy:pointer-events-none aria-busy:cursor-default ${disabled ? "cursor-not-allowed faded" : "cursor-pointer"} ${sizes[size]} ${looks[look]}`}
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
