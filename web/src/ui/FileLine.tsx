import type { ReactNode } from "react";

import { Icon } from "./Icon";

type Props = { sign?: "good" | "look"; children: ReactNode };

/** One line about a file: what was found in it, or what is wrong with it. */
export function FileLine({ sign, children }: Props) {
  return (
    <p
      className={`flex items-start gap-1.5 text-sm ${sign === "look" ? "text-symptom" : "text-ink-muted"}`}
    >
      {sign ? (
        <span className={`mt-0.5 ${sign === "good" ? "text-good" : ""}`}>
          <Icon name={sign === "good" ? "check" : "warning"} />
        </span>
      ) : null}
      <span>{children}</span>
    </p>
  );
}
