import { createFileRoute, useNavigate } from "@tanstack/react-router";

import { LoginPage } from "../ui/LoginPage";

export const Route = createFileRoute("/login")({ component: Login });

function Login() {
  const navigate = useNavigate();
  return <LoginPage onLoggedIn={() => void navigate({ to: "/sessions" })} />;
}
