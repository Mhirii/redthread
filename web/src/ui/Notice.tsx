import type { ReactNode } from "react";

import { ApiFailure } from "../api/client";
import { text } from "../text/en";
import { Icon } from "./Icon";

const tones = {
  /** Someone has to look at it. */
  look: { role: "status", border: "border-symptom", colour: "text-symptom", icon: "warning" },
  /** It stopped something. */
  stopped: { role: "alert", border: "border-cause", colour: "text-cause", icon: "close" },
  news: { role: "status", border: "border-info", colour: "text-info", icon: "clock" },
} as const;

type Props = {
  tone: keyof typeof tones;
  title: string;
  /** Why it matters. */
  children?: ReactNode;
  /** The buttons that fix it. */
  actions?: ReactNode;
};

export function Notice({ tone, title, children, actions }: Props) {
  const look = tones[tone];
  return (
    <div
      className={`flex gap-3 rounded-m border-notice border-solid bg-surface-panel px-4 py-3 text-ink ${look.border}`}
    >
      <span className={`mt-0.5 ${look.colour}`}>
        <Icon name={look.icon} />
      </span>
      <div className="flex flex-col items-start gap-3">
        <div role={look.role}>
          <p className="font-semibold">{title}</p>
          {children ? <p className="mt-0.5">{children}</p> : null}
        </div>
        {actions ? <div className="flex flex-wrap gap-2">{actions}</div> : null}
      </div>
    </div>
  );
}

/** What went wrong with a request. */
export function whatWentWrong(error: Error): string {
  const code = error instanceof ApiFailure ? error.code : "internal";
  // A newer server could answer with a code this page doesn't know.
  return text.errors[code] ?? text.errors.internal;
}

/** Nothing when nothing went wrong. */
export function ErrorNotice({ error, actions }: { error: Error | null; actions?: ReactNode }) {
  return error ? <Notice tone="stopped" title={whatWentWrong(error)} actions={actions} /> : null;
}
