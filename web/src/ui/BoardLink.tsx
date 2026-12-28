import { Link, type LinkProps } from "@tanstack/react-router";

type Where = Pick<LinkProps, "to" | "params">;

/** A link that stands on the page's background. */
export function BoardLink({ children, ...where }: Where & { children: string }) {
  return (
    <Link
      {...where}
      // Or Safari's Tab key skips it.
      tabIndex={0}
      className="on-board w-fit rounded-s font-medium wrap-anywhere text-on-board-info underline underline-offset-3"
    >
      {children}
    </Link>
  );
}
