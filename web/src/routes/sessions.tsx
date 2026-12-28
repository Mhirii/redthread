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
      below={<BoardLink to="/about">{text.about.link}</BoardLink>}
    />
  );
}
