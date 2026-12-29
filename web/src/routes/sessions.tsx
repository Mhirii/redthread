import { useQueryClient } from "@tanstack/react-query";
import { createFileRoute, useNavigate } from "@tanstack/react-router";

import { MorePages } from "../ui/MorePages";
import { PageBar } from "../ui/PageBar";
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
      bar={<PageBar here={null} />}
      below={<MorePages />}
    />
  );
}
