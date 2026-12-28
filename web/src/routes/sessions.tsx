import { useQueryClient } from "@tanstack/react-query";
import { createFileRoute, useNavigate } from "@tanstack/react-router";

import { text } from "../text/en";
import { BoardLink } from "../ui/BoardLink";
import { SessionsPage } from "../ui/SessionsPage";

export const Route = createFileRoute("/sessions")({ component: Sessions });

function Sessions() {
  const navigate = useNavigate();
  const queries = useQueryClient();
  const leave = async () => {
    await navigate({ to: "/login" });
    queries.clear();
  };
  return (
    <SessionsPage
      onLoggedOut={() => void leave()}
      below={
        <nav aria-label={text.sessions.more} className="flex flex-wrap gap-x-6 gap-y-2">
          <BoardLink to="/demo/$board" params={{ board: "checkout" }}>
            {text.board.demoLink}
          </BoardLink>
          <BoardLink to="/demo/$board" params={{ board: "incidents" }}>
            {text.board.bigDemoLink}
          </BoardLink>
          <BoardLink to="/about">{text.about.link}</BoardLink>
        </nav>
      }
    />
  );
}
