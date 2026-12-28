import { useQuery } from "@tanstack/react-query";
import { createFileRoute, Navigate, useNavigate } from "@tanstack/react-router";

import { campaignQuery, projectQuery } from "../api/queries";
import { text } from "../text/en";
import { LOADING_WAITS } from "../theme/times";
import { CampaignPage } from "../ui/CampaignPage";
import { LoadingScreen } from "../ui/LoadingScreen";

export const Route = createFileRoute("/campaigns/$campaign")({ component: Campaign });

function Campaign() {
  const { campaign } = Route.useParams();
  const navigate = useNavigate();
  const found = useQuery(campaignQuery(campaign));
  const project = useQuery({
    ...projectQuery(found.data?.project ?? ""),
    enabled: found.data !== undefined,
  });
  // A client gets the board of a campaign, and nothing else of it.
  if (project.data?.role === "view") {
    return <Navigate to="/campaigns/$campaign/board" params={{ campaign }} replace />;
  }
  // Clients aren't given the runs, so nothing asks for them before the role is known.
  if (!project.data && !found.error && !project.error) {
    return <LoadingScreen now={text.runs.loading} wait={LOADING_WAITS} />;
  }
  return (
    <CampaignPage
      key={campaign}
      campaign={campaign}
      onCreated={(run) => void navigate({ to: "/runs/$run", params: { run } })}
    />
  );
}
