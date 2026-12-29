import { usePageTitle } from "./usePageTitle";

/** The page's heading, which also names the browser's tab. */
export function PageTitle({
  tab,
  small = false,
  children,
}: {
  tab: string;
  /** Something else is the biggest on this page. */
  small?: boolean;
  children: string;
}) {
  return (
    <h1
      ref={usePageTitle(tab)}
      tabIndex={-1}
      className={`wrap-anywhere outline-none ${small ? "font-semibold" : "title text-2xl"}`}
    >
      {children}
    </h1>
  );
}
