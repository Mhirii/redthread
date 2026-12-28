import type { ReactNode } from "react";

import { usePageTitle } from "./usePageTitle";

type Props = {
  title: string;
  /** The browser tab's name. */
  tab: string;
  /** A word beside the title, such as "Demo". */
  mark?: string;
  /** Takes the room that is left, and scrolls when it isn't enough. */
  children: ReactNode;
  end: ReactNode;
};

/** The bar at the top of every page inside a project. */
export function TopBar({ title, tab, mark, children, end }: Props) {
  return (
    <header className="z-(--layer-panel) flex h-13.5 flex-none items-center gap-3 border-b border-border-card bg-surface-bar pr-4 pl-5 text-on-bar">
      <h1
        ref={usePageTitle(tab)}
        tabIndex={-1}
        className="title max-w-80 truncate text-xl outline-none lg:max-w-60 lg:flex-none 2xl:max-w-80"
      >
        {title}
      </h1>
      {mark ? (
        <span className="rounded-s border border-border-control px-1.5 text-sm text-on-bar-muted">
          {mark}
        </span>
      ) : null}
      {children}
      <div className="ml-auto flex flex-none items-center gap-2">{end}</div>
    </header>
  );
}
