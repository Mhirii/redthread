import { createRootRoute, Outlet } from "@tanstack/react-router";

import { KeepTheme } from "../ui/KeepTheme";
import { Toaster } from "../ui/Toaster";

export const Route = createRootRoute({ component: Root });

function Root() {
  return (
    <>
      <Outlet />
      <Toaster />
      <KeepTheme />
    </>
  );
}
