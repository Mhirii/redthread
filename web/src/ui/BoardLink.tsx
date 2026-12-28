import { Link } from "@tanstack/react-router";

/** A link that stands on the page's background. */
export function BoardLink({
  to,
  children,
}: {
  to: "/" | "/about" | "/sessions";
  children: string;
}) {
  return (
    <Link
      to={to}
      // Or Safari's Tab key skips it.
      tabIndex={0}
      className="on-board w-fit rounded-s font-medium text-on-board-info underline underline-offset-3"
    >
      {children}
    </Link>
  );
}
