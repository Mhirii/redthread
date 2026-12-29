import { createFileRoute, useNavigate } from "@tanstack/react-router";

import { ProjectsPage } from "../ui/ProjectsPage";

export const Route = createFileRoute("/projects/")({ component: Projects });

function Projects() {
  const navigate = useNavigate();
  return (
    <ProjectsPage
      onCreated={(project) => void navigate({ to: "/projects/$project", params: { project } })}
      onCampaign={(campaign) => void navigate({ to: "/campaigns/$campaign", params: { campaign } })}
    />
  );
}
