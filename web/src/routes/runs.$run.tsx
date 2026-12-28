import { createFileRoute } from "@tanstack/react-router";

import { RunPage } from "../ui/RunPage";

export const Route = createFileRoute("/runs/$run")({ component: Run });

function Run() {
  const { run } = Route.useParams();
  return <RunPage key={run} run={run} />;
}
