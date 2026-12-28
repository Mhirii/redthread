import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { createRouter, RouterProvider } from "@tanstack/react-router";
import { StrictMode, useEffect } from "react";
import { createRoot } from "react-dom/client";

import { whenLoggedOut } from "./api";
import { routeTree } from "./generated/routeTree.gen";
import { text } from "./text/en";
import { Broken, NotFound } from "./ui/Fallbacks";
import { hideLoading } from "./ui/drawLoading";
import { LoadingScreen } from "./ui/LoadingScreen";
import { LOADING_WAITS } from "./theme/times";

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
  // The page before stays until then, and the next one shows as soon as it is there. The loading
  // screen has already waited its moment by then.
  defaultPendingComponent: () => <LoadingScreen now={text.loading.page} />,
  defaultPendingMs: LOADING_WAITS,
  defaultPendingMinMs: 0,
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

function App() {
  useEffect(hideLoading, []);
  return (
    <StrictMode>
      <QueryClientProvider client={queries}>
        <RouterProvider router={router} />
      </QueryClientProvider>
    </StrictMode>
  );
}

/** Draws the page once its own code is here too, so the loading screen gives way to all of it. */
export async function open() {
  const root = document.getElementById("root");
  if (!root) throw new Error("index.html has no #root element");
  await router.load();
  createRoot(root).render(<App />);
}
