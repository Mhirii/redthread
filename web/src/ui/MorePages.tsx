import { text } from "../text/en";
import { BoardLink } from "./BoardLink";

/** Links to the pages that belong to no project. */
export function MorePages() {
  return (
    <nav aria-label={text.more.label} className="flex flex-wrap gap-x-6 gap-y-2">
      <BoardLink to="/demo/$board" params={{ board: "checkout" }}>
        {text.board.demoLink}
      </BoardLink>
      <BoardLink to="/demo/$board" params={{ board: "incidents" }}>
        {text.board.bigDemoLink}
      </BoardLink>
      <BoardLink to="/about">{text.about.link}</BoardLink>
    </nav>
  );
}
