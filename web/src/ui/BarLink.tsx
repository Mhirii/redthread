import { Link, type LinkProps } from "@tanstack/react-router";

import { type ButtonLook, buttonLook } from "./buttonLook";

type Where = Pick<LinkProps, "to" | "params" | "search">;

type Props = Where & { look?: ButtonLook; children: string };

/** Goes somewhere, and looks like a button. */
export function BarLink({ look, children, ...where }: Props) {
  return (
    <Link
      {...where}
      // Or Safari's Tab key skips it.
      tabIndex={0}
      className={`${buttonLook(look ?? "plain", "m")} flex-none hover:tint-hover active:tint-press`}
    >
      {children}
    </Link>
  );
}
