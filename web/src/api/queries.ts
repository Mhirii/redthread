import { queryOptions } from "@tanstack/react-query";

import { type Demo, fakeApi } from "./fake";
import { api } from "./index";

export const sessionsQuery = queryOptions({ queryKey: ["sessions"], queryFn: api.sessions });

export const demoQuery = (demo: Demo) =>
  queryOptions({
    queryKey: ["demo", demo],
    queryFn: async () => {
      // Only this can tell whether someone is logged in.
      await api.sessions();
      const board = await fakeApi(demo);
      return board.load();
    },
    // It never changes, and working it out again would throw away what was done to it.
    staleTime: Infinity,
  });
