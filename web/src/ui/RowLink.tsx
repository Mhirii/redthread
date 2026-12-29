import { Link, type LinkProps } from "@tanstack/react-router";

/** Opens what a row is about. */
export function RowLink({
  children,
  ...where
}: Pick<LinkProps, "to" | "params" | "search"> & { children: string }) {
  return (
    <Link
      {...where}
      // Or Safari's Tab key skips it.
      tabIndex={0}
      className="rounded-s underline decoration-border-control underline-offset-3 hover:decoration-current"
    >
      {children}
    </Link>
  );
}
