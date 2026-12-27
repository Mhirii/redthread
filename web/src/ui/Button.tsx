import type { ComponentProps } from "react";

const look = {
  primary: "border-action bg-action text-on-action hover:bg-action-hover",
  secondary: "border-control-border bg-panel text-content hover:bg-control-hover",
  danger: "border-danger bg-panel text-danger hover:bg-control-hover",
};

export const focusRing =
  "focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-focus";

export function buttonClass(kind: keyof typeof look = "secondary") {
  return `rounded-md border px-3 py-1.5 text-sm font-medium transition-colors cursor-pointer disabled:cursor-default disabled:opacity-60 ${focusRing} ${look[kind]}`;
}

type Props = ComponentProps<"button"> & { kind?: keyof typeof look };

export function Button({ kind, type = "button", ...props }: Props) {
  return <button type={type} className={buttonClass(kind)} {...props} />;
}
