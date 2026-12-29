import "../theme/board.css";

import type { ReactNode } from "react";

type Props = {
  name: string;
  line: string;
  end?: ReactNode;
  /** One card wide. */
  narrow?: boolean;
};

/** The group that holds the cards about one thing. The board gives it its size. */
export function Problem({ name, line, end, narrow = false }: Props) {
  return (
    <div className="problem" data-narrow={narrow || undefined}>
      <div className="problem-head">
        {/* A client gets no name until it is public. */}
        {name ? (
          <h2 className="problem-name">
            {name}
            {end}
          </h2>
        ) : null}
        <p className="problem-line">{line}</p>
      </div>
    </div>
  );
}
