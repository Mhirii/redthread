import type { ReactNode } from "react";

import { Icon } from "./Icon";

type Props = {
  who: string;
  /** An AI or an algorithm. */
  robot?: boolean;
  /** An icon instead of the first letter. */
  icon?: boolean;
  when: string;
  children: ReactNode;
};

/** One entry of a discussion, or of what happened. */
export function Message({ who, robot = false, icon = false, when, children }: Props) {
  return (
    <li className="mb-4 flex gap-3">
      <span
        aria-hidden="true"
        className={`grid size-7 flex-none place-items-center rounded-full text-sm font-semibold tint-hover ${robot ? "text-info" : ""}`}
      >
        {robot || icon ? <Icon name={robot ? "robot" : "person"} /> : who.slice(0, 1)}
      </span>
      <div className="min-w-0">
        <p className="text-sm text-ink-muted">
          <b className="font-semibold text-ink">{who}</b> {when}
        </p>
        <div className="text-lg wrap-anywhere whitespace-pre-line">{children}</div>
      </div>
    </li>
  );
}
