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

export const workspacesQuery = queryOptions({ queryKey: ["workspaces"], queryFn: api.workspaces });

export const projectsQuery = queryOptions({ queryKey: ["projects"], queryFn: api.projects });

export const projectQuery = (id: string) =>
  queryOptions({ queryKey: ["projects", id], queryFn: async () => api.project(id) });

export const campaignsQuery = (project: string) =>
  queryOptions({
    queryKey: ["projects", project, "campaigns"],
    queryFn: async () => api.campaigns(project),
  });

export const campaignQuery = (id: string) =>
  queryOptions({ queryKey: ["campaigns", id], queryFn: async () => api.campaign(id) });

export const runsQuery = (campaign: string) =>
  queryOptions({
    queryKey: ["campaigns", campaign, "runs"],
    queryFn: async () => api.runs(campaign),
  });

export const runQuery = (id: string) =>
  queryOptions({ queryKey: ["runs", id], queryFn: async () => api.run(id) });
