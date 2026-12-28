import "../theme/board.css";

import type { ReactNode } from "react";

/** The group that holds the cards about one thing. The board gives it its size. */
export function Problem({ name, line, end }: { name: string; line: string; end?: ReactNode }) {
  return (
    <div className="problem">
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
