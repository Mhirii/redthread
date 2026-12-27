import "./main.css";

import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { createRouter, RouterProvider } from "@tanstack/react-router";
import { StrictMode } from "react";
import { createRoot } from "react-dom/client";

import { whenLoggedOut } from "./api";
import { routeTree } from "./generated/routeTree.gen";
import { Broken, NotFound } from "./ui/Fallbacks";

// The client handles an expired login itself, and retrying would only delay other errors. `always`
// shows that the server can't be reached instead of waiting for the network.
const queries = new QueryClient({
  defaultOptions: {
    queries: { retry: false, networkMode: "always" },
    mutations: { networkMode: "always" },
  },
});

const router = createRouter({
  routeTree,
  defaultNotFoundComponent: NotFound,
  defaultErrorComponent: Broken,
});

declare module "@tanstack/react-router" {
  interface Register {
    router: typeof router;
  }
}

async function leave() {
  await router.navigate({ to: "/login" });
  queries.clear();
}
whenLoggedOut(() => void leave());

const root = document.getElementById("root");
if (!root) throw new Error("index.html has no #root element");

createRoot(root).render(
  <StrictMode>
    <QueryClientProvider client={queries}>
      <RouterProvider router={router} />
    </QueryClientProvider>
  </StrictMode>,
);
