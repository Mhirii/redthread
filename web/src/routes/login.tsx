import { createFileRoute, useNavigate } from "@tanstack/react-router";

import { text } from "../text/en";
import { BoardLink } from "../ui/BoardLink";
import { LoginPage } from "../ui/LoginPage";

export const Route = createFileRoute("/login")({ component: Login });

function Login() {
  const navigate = useNavigate();
  return (
    <LoginPage
      onLoggedIn={() => void navigate({ to: "/sessions" })}
      below={<BoardLink to="/about">{text.about.link}</BoardLink>}
    />
  );
}
