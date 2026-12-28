import { createFileRoute, useNavigate } from "@tanstack/react-router";

import { CampaignPage } from "../ui/CampaignPage";

export const Route = createFileRoute("/campaigns/$campaign")({ component: Campaign });

function Campaign() {
  const { campaign } = Route.useParams();
  const navigate = useNavigate();
  return (
    <CampaignPage
      key={campaign}
      campaign={campaign}
      onCreated={(run) => void navigate({ to: "/runs/$run", params: { run } })}
    />
  );
}
