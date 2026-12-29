import type { Reconcile } from "../generated/Reconcile";
import type { Reconciled } from "../generated/Reconciled";
import type { AddedIncidents } from "../generated/AddedIncidents";
import type { HistoryEntry } from "../generated/board/HistoryEntry";
import type { Message } from "../generated/board/Message";
import type { Say } from "../generated/Say";
import type { Campaign } from "../generated/Campaign";
import type { AgentWork } from "../generated/AgentWork";
import type { AskAgent } from "../generated/AskAgent";
import type { AnswerDependency } from "../generated/AnswerDependency";
import type { ChangeBoard } from "../generated/ChangeBoard";
import type { Changed } from "../generated/Changed";
import type { ChangePassword } from "../generated/ChangePassword";
import type { ChooseLabel } from "../generated/ChooseLabel";
import type { ChooseTheme } from "../generated/ChooseTheme";
import type { CreatedToken } from "../generated/CreatedToken";
import type { DescribeRun } from "../generated/DescribeRun";
import type { FileSettings } from "../generated/FileSettings";
import type { ListedRun } from "../generated/ListedRun";
import type { LoginRequest } from "../generated/LoginRequest";
import type { Me } from "../generated/Me";
import type { MetricCurve } from "../generated/MetricCurve";
import type { MovedEdges } from "../generated/analysis/MovedEdges";
import type { NewName } from "../generated/NewName";
import type { NewToken } from "../generated/NewToken";
import type { NewUpload } from "../generated/NewUpload";
import type { Project } from "../generated/Project";
import type { ReadSla } from "../generated/ReadSla";
import type { ReportChoices } from "../generated/ReportChoices";
import type { ReportPage } from "../generated/ReportPage";
import type { Run } from "../generated/Run";
import type { DataToFetch } from "../generated/DataToFetch";
import type { RunAnalysis } from "../generated/RunAnalysis";
import type { RunFile } from "../generated/RunFile";
import type { RunWithFiles } from "../generated/RunWithFiles";
import type { ScriptResults } from "../generated/script/ScriptResults";
import type { SearchFor } from "../generated/SearchFor";
import type { SearchResult } from "../generated/SearchResult";
import type { Session } from "../generated/Session";
import type { SlaFile } from "../generated/SlaFile";
import type { Releases } from "../generated/analysis/Releases";
import type { Slas } from "../generated/analysis/Slas";
import type { StepOnBoard } from "../generated/StepOnBoard";
import type { Stepped } from "../generated/Stepped";
import type { TokenSettings } from "../generated/TokenSettings";
import type { Unexplained } from "../generated/Unexplained";
import type { WordSentence } from "../generated/WordSentence";
import type { Workspace } from "../generated/Workspace";
import { READING_WAITS } from "../theme/times";
import type { WriteReport } from "../generated/WriteReport";
import { ApiFailure, type Client, read } from "./client";
import type { ServerReading } from "./evidence";
import type { BanishedProject } from "../generated/BanishedProject";
import type { Obliteration } from "../generated/Obliteration";
import type { ProjectContents } from "../generated/ProjectContents";

/** IDs come from the address too, where anyone can write anything. */
const of = encodeURIComponent;

const ofCard = (campaign: string, card: string, what: "messages" | "history" | "reading") =>
  `/api/campaigns/${of(campaign)}/board/cards/${of(card)}/${what}`;

const ofAi = (campaign: string) => `/api/campaigns/${of(campaign)}/board/requests`;

/** Results that were stored before people could correct them don't have these three. */
const whole = ({ guesses, chosen, dependencies, ...others }: ScriptResults): ScriptResults => ({
  ...others,
  guesses: guesses ?? [],
  chosen: chosen ?? [],
  dependencies: dependencies.map((one) => ({ ...one, said: one.said ?? null })),
});

/** The same for results from before the edges of the phases could be moved, or time left out. */
const withAll = ({ result, ...others }: RunAnalysis): RunAnalysis => ({
  ...others,
  result: result && {
    ...result,
    edges: result.edges ?? "guessed",
    guess: result.guess ?? result.phases.map(({ phase }) => phase),
    left_out: result.left_out ?? [],
  },
});

export function createApi(client: Client) {
  return {
    logIn: (body: LoginRequest) => client("POST", "/api/auth/login", body),
    logOut: () => client("POST", "/api/auth/logout"),
    /** Costs next to nothing, and renews the login when it has expired. */
    checkLogin: () => client("GET", "/api/me"),
    me: async () => read<Me>(await client("GET", "/api/me")),
    chooseTheme: (theme: Me["theme"]) =>
      client("PUT", "/api/me/theme", { theme } satisfies ChooseTheme),
    sessions: async () => read<Session[]>(await client("GET", "/api/sessions")),
    revokeSession: (id: string) => client("POST", `/api/sessions/${of(id)}/revoke`),
    revokeOtherSessions: () => client("POST", "/api/sessions/revoke-others"),
    /** The only answer that holds the token. */
    createToken: async (name: string, publicOnly: boolean) =>
      read<CreatedToken>(
        await client("POST", "/api/tokens", { name, public_only: publicOnly } satisfies NewToken),
      ),
    letTokenApprove: (id: string, approve: boolean) =>
      client("PUT", `/api/tokens/${of(id)}`, { approve } satisfies TokenSettings),
    revokeToken: (id: string) => client("POST", `/api/tokens/${of(id)}/revoke`),
    workspaces: async () => read<Workspace[]>(await client("GET", "/api/workspaces")),
    projects: async () => read<Project[]>(await client("GET", "/api/projects")),
    project: async (id: string) => read<Project>(await client("GET", `/api/projects/${of(id)}`)),
    createProject: async (workspace: string, name: string) =>
      read<Project>(await client("POST", `/api/workspaces/${of(workspace)}/projects`, { name })),
    renameProject: async (id: string, name: string) =>
      read<Project>(await client("PUT", `/api/projects/${of(id)}`, { name } satisfies NewName)),
    /** The words are in the body, so that no address or log has them. */
    search: async (project: string, words: string) =>
      read<SearchResult>(
        await client("POST", `/api/projects/${of(project)}/search`, { words } satisfies SearchFor),
      ),
    /** It disappears for everyone, and can be brought back for a while. */
    banish: (project: string) => client("PUT", `/api/projects/${of(project)}/banished`),
    bringBack: (project: string) => client("DELETE", `/api/projects/${of(project)}/banished`),
    /** Only those that this person may bring back. */
    banished: async () => read<BanishedProject[]>(await client("GET", "/api/banished")),
    contents: async (project: string) =>
      read<ProjectContents>(await client("GET", `/api/projects/${of(project)}/contents`)),
    /** Deletes it for good. The answer comes before the work is done. */
    obliterate: (project: string, name: string) =>
      client("POST", `/api/projects/${of(project)}/obliteration`, { name }),
    obliteration: async (project: string) =>
      read<Obliteration>(await client("GET", `/api/projects/${of(project)}/obliteration`)),
    campaigns: async (project: string) =>
      read<Campaign[]>(await client("GET", `/api/projects/${of(project)}/campaigns`)),
    releases: async (project: string) =>
      read<Releases>(await client("GET", `/api/projects/${of(project)}/releases`)),
    /** For editors only. */
    toFetch: async (campaign: string) =>
      read<DataToFetch>(await client("GET", `/api/campaigns/${of(campaign)}/to-fetch`)),
    campaign: async (id: string) => read<Campaign>(await client("GET", `/api/campaigns/${of(id)}`)),
    createCampaign: async (project: string, name: string) =>
      read<Campaign>(await client("POST", `/api/projects/${of(project)}/campaigns`, { name })),
    renameCampaign: async (id: string, name: string) =>
      read<Campaign>(await client("PUT", `/api/campaigns/${of(id)}`, { name } satisfies NewName)),
    saveSla: async (campaign: string, body: Slas) =>
      read<Campaign>(await client("PUT", `/api/campaigns/${of(campaign)}/sla`, body)),
    /** Saves nothing. */
    readSla: async (campaign: string, body: SlaFile) =>
      read<ReadSla>(await client("POST", `/api/campaigns/${of(campaign)}/sla/read`, body)),
    reportFile: async (campaign: string, end: "md" | "pptx", choices: ReportChoices) => {
      const chosen = new URLSearchParams(choices).toString();
      const answer = await client("GET", `/api/campaigns/${of(campaign)}/report.${end}?${chosen}`);
      return answer.blob();
    },
    report: async (campaign: string, version: ReportChoices["version"]) =>
      read<ReportPage>(
        await client("GET", `/api/campaigns/${of(campaign)}/report?version=${version}`),
      ),
    /** The first time and for each update. */
    writeReport: async (campaign: string, body: WriteReport) =>
      read<Changed>(await client("POST", `/api/campaigns/${of(campaign)}/report`, body)),
    wordSentence: async (campaign: string, sentence: string, body: WordSentence) =>
      read<Changed>(
        await client(
          "PUT",
          `/api/campaigns/${of(campaign)}/report/sentences/${of(sentence)}`,
          body,
        ),
      ),
    unexplained: async (campaign: string) =>
      read<Unexplained>(await client("GET", `/api/campaigns/${of(campaign)}/report/unexplained`)),
    runs: async (campaign: string) =>
      read<ListedRun[]>(await client("GET", `/api/campaigns/${of(campaign)}/runs`)),
    run: async (id: string) => read<RunWithFiles>(await client("GET", `/api/runs/${of(id)}`)),
    createRun: async (campaign: string, body: DescribeRun) =>
      read<Run>(await client("POST", `/api/campaigns/${of(campaign)}/runs`, body)),
    analysis: async (run: string) =>
      withAll(await read<RunAnalysis>(await client("GET", `/api/runs/${of(run)}/analysis`))),
    /** Between two moments, in milliseconds since 1970. */
    metrics: async (run: string, { start, end }: { start: number; end: number }) =>
      read<MetricCurve[]>(
        await client("GET", `/api/runs/${of(run)}/metrics?start=${start}&end=${end}`),
      ),
    movePhases: (run: string, body: MovedEdges) =>
      client("PUT", `/api/runs/${of(run)}/phases`, body),
    /** Goes back to the guess. */
    resetPhases: (run: string) => client("DELETE", `/api/runs/${of(run)}/phases`),
    describeRun: (id: string, body: DescribeRun) => client("PUT", `/api/runs/${of(id)}`, body),
    /** The same batch again adds nothing twice. */
    putOnBoard: async (run: string, batch: string) =>
      read<AddedIncidents>(await client("POST", `/api/runs/${of(run)}/board`, { batch })),
    script: async (run: string) =>
      whole(await read<ScriptResults>(await client("GET", `/api/runs/${of(run)}/script`))),
    chooseLabel: (run: string, body: ChooseLabel) =>
      client("PUT", `/api/runs/${of(run)}/script/labels`, body),
    answerDependency: (run: string, body: AnswerDependency) =>
      client("PUT", `/api/runs/${of(run)}/script/dependencies`, body),
    announceFile: async (run: string, body: NewUpload) =>
      read<RunFile>(await client("POST", `/api/runs/${of(run)}/files`, body)),
    sendPart: (file: string, number: number, part: Blob) =>
      client("PUT", `/api/files/${of(file)}/parts/${number}`, part),
    finishUpload: (file: string) => client("POST", `/api/files/${of(file)}/complete`),
    /** What is in a file, as it was uploaded. */
    content: async (file: string): Promise<Blob> => {
      const answer = await client(
        "GET",
        `/api/files/${of(file)}/download`,
        undefined,
        READING_WAITS,
      );
      try {
        return await answer.blob();
      } catch {
        // The rest of it never came.
        throw new ApiFailure("unreachable");
      }
    },
    changeFile: (file: string, body: FileSettings) =>
      client("PUT", `/api/files/${of(file)}/settings`, body),
    changeBoard: async (campaign: string, body: ChangeBoard) =>
      read<Changed>(await client("POST", `/api/campaigns/${of(campaign)}/board/changes`, body)),
    step: async (campaign: string, way: "undo" | "redo", batch: string) =>
      read<Stepped>(
        await client("POST", `/api/campaigns/${of(campaign)}/board/${way}`, {
          batch,
        } satisfies StepOnBoard),
      ),
    reconcile: async (campaign: string, body: Reconcile) =>
      read<Reconciled>(
        await client("POST", `/api/campaigns/${of(campaign)}/board/reconcile`, body),
      ),
    messages: async (campaign: string, card: string) =>
      read<Message[]>(await client("GET", ofCard(campaign, card, "messages"))),
    say: async (campaign: string, card: string, body: Say) =>
      read<Message[]>(await client("POST", ofCard(campaign, card, "messages"), body)),
    work: async (campaign: string) => read<AgentWork>(await client("GET", ofAi(campaign))),
    ask: async (campaign: string, body: AskAgent) =>
      read<AgentWork>(await client("POST", ofAi(campaign), body)),
    stop: async (campaign: string, request: string) =>
      read<AgentWork>(await client("POST", `${ofAi(campaign)}/${of(request)}/stop`)),
    cardHistory: async (campaign: string, card: string) =>
      read<HistoryEntry[]>(await client("GET", ofCard(campaign, card, "history"))),
    /** What a piece of evidence shows. */
    reading: async (campaign: string, card: string) =>
      read<ServerReading>(
        await client("GET", ofCard(campaign, card, "reading"), undefined, READING_WAITS),
      ),
    changePassword: (body: ChangePassword) => client("PUT", "/api/me/password", body),
  };
}
