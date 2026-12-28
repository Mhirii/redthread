import type { Campaign } from "../generated/Campaign";
import type { ChangePassword } from "../generated/ChangePassword";
import type { DescribeRun } from "../generated/DescribeRun";
import type { FileSettings } from "../generated/FileSettings";
import type { ListedRun } from "../generated/ListedRun";
import type { LoginRequest } from "../generated/LoginRequest";
import type { NewName } from "../generated/NewName";
import type { NewUpload } from "../generated/NewUpload";
import type { Project } from "../generated/Project";
import type { Run } from "../generated/Run";
import type { RunFile } from "../generated/RunFile";
import type { RunWithFiles } from "../generated/RunWithFiles";
import type { Session } from "../generated/Session";
import type { Workspace } from "../generated/Workspace";
import { type Client, read } from "./client";

/** IDs come from the address too, where anyone can write anything. */
const of = encodeURIComponent;

export function createApi(client: Client) {
  return {
    logIn: (body: LoginRequest) => client("POST", "/api/auth/login", body),
    logOut: () => client("POST", "/api/auth/logout"),
    /** Costs next to nothing, and renews the login when it has expired. */
    checkLogin: () => client("GET", "/api/me"),
    sessions: async () => read<Session[]>(await client("GET", "/api/sessions")),
    revokeSession: (id: string) => client("POST", `/api/sessions/${of(id)}/revoke`),
    revokeOtherSessions: () => client("POST", "/api/sessions/revoke-others"),
    workspaces: async () => read<Workspace[]>(await client("GET", "/api/workspaces")),
    projects: async () => read<Project[]>(await client("GET", "/api/projects")),
    project: async (id: string) => read<Project>(await client("GET", `/api/projects/${of(id)}`)),
    createProject: async (workspace: string, name: string) =>
      read<Project>(await client("POST", `/api/workspaces/${of(workspace)}/projects`, { name })),
    renameProject: async (id: string, name: string) =>
      read<Project>(await client("PUT", `/api/projects/${of(id)}`, { name } satisfies NewName)),
    campaigns: async (project: string) =>
      read<Campaign[]>(await client("GET", `/api/projects/${of(project)}/campaigns`)),
    campaign: async (id: string) => read<Campaign>(await client("GET", `/api/campaigns/${of(id)}`)),
    createCampaign: async (project: string, name: string) =>
      read<Campaign>(await client("POST", `/api/projects/${of(project)}/campaigns`, { name })),
    renameCampaign: async (id: string, name: string) =>
      read<Campaign>(await client("PUT", `/api/campaigns/${of(id)}`, { name } satisfies NewName)),
    runs: async (campaign: string) =>
      read<ListedRun[]>(await client("GET", `/api/campaigns/${of(campaign)}/runs`)),
    run: async (id: string) => read<RunWithFiles>(await client("GET", `/api/runs/${of(id)}`)),
    createRun: async (campaign: string, body: DescribeRun) =>
      read<Run>(await client("POST", `/api/campaigns/${of(campaign)}/runs`, body)),
    describeRun: (id: string, body: DescribeRun) => client("PUT", `/api/runs/${of(id)}`, body),
    announceFile: async (run: string, body: NewUpload) =>
      read<RunFile>(await client("POST", `/api/runs/${of(run)}/files`, body)),
    sendPart: (file: string, number: number, part: Blob) =>
      client("PUT", `/api/files/${of(file)}/parts/${number}`, part),
    finishUpload: (file: string) => client("POST", `/api/files/${of(file)}/complete`),
    changeFile: (file: string, body: FileSettings) =>
      client("PUT", `/api/files/${of(file)}/settings`, body),
    changePassword: (body: ChangePassword) => client("PUT", "/api/me/password", body),
  };
}
