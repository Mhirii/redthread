import { createFileRoute, useNavigate } from "@tanstack/react-router";

import { ProjectPage } from "../ui/ProjectPage";

export const Route = createFileRoute("/projects/$project")({ component: Project });

function Project() {
  const { project } = Route.useParams();
  const navigate = useNavigate();
  return (
    <ProjectPage
      key={project}
      project={project}
      onCreated={(campaign) => void navigate({ to: "/campaigns/$campaign", params: { campaign } })}
      onGone={async () => navigate({ to: "/projects" })}
    />
  );
}
