import { usePageTitle } from "./usePageTitle";

/** The page's heading, which also names the browser's tab. */
export function PageTitle({ tab, children }: { tab: string; children: string }) {
  return (
    <h1 ref={usePageTitle(tab)} tabIndex={-1} className="title text-2xl wrap-anywhere outline-none">
      {children}
    </h1>
  );
}
