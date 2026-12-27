import { createRootRoute, Outlet } from "@tanstack/react-router";

import { Toasts } from "../ui/Toasts";

export const Route = createRootRoute({ component: Root });

function Root() {
  return (
    <>
      <Outlet />
      <Toasts />
    </>
  );
}
