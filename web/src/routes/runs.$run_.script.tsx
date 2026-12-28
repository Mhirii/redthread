import { createFileRoute } from "@tanstack/react-router";

import { ScriptPage } from "../ui/ScriptPage";

export const Route = createFileRoute("/runs/$run_/script")({ component: Script });

function Script() {
  const { run } = Route.useParams();
  return <ScriptPage key={run} run={run} />;
}
