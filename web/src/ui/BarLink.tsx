import { Link, type LinkProps } from "@tanstack/react-router";

import { type ButtonLook, buttonLook } from "./buttonLook";

type Where = Pick<LinkProps, "to" | "params" | "search">;

type Props = Where & { look?: ButtonLook; children: string };

/** A link is never "enabled", as the looks of a button have it. */
const hovers = {
  main: "hover:action-hover active:action-press",
  danger: "hover:danger-hover active:danger-press",
  plain: "hover:tint-hover active:tint-press",
  quiet: "hover:tint-hover active:tint-press",
};

/** Goes somewhere, and looks like a button. */
export function BarLink({ look = "plain", children, ...where }: Props) {
  return (
    <Link
      {...where}
      // Or Safari's Tab key skips it.
      tabIndex={0}
      className={`${buttonLook(look, "m")} flex-none ${hovers[look]}`}
    >
      {children}
    </Link>
  );
}
