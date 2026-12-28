/* The board of a campaign, from the server. One stream brings all of it, and then every change. */
import { type QueryClient, queryOptions, skipToken } from "@tanstack/react-query";

import type { BoardNews } from "../generated/BoardNews";
import type { WholeBoard } from "../generated/WholeBoard";
import { LIVE_TRIES } from "../theme/times";
import type { BoardApi, CampaignBoard, Parts } from "./board";
import { ApiFailure } from "./client";
import { api } from "./index";
import { isHidden } from "./queries";

/** What the server has so far. */
export const BOARD_PARTS: Parts = { change: false, files: false, ai: false, talk: false };

/** Nothing asks for it. `followBoard` writes it. */
export const boardQuery = (campaign: string) =>
  queryOptions<CampaignBoard>({
    queryKey: ["campaigns", campaign, "board"],
    queryFn: skipToken,
    staleTime: Infinity,
  });

type Items<T> = { [id in string]?: T };

/** Those that are gone come as null. */
function merge<T>(items: Items<T>, changes: Items<T | null>): { [id in string]: T } {
  const all = Object.entries({ ...items, ...changes });
  const left = all.flatMap(([id, item]) => (item ? [[id, item] as const] : []));
  // In the order of the server, or files would change places once the whole board comes again.
  return Object.fromEntries(left.toSorted(([a], [b]) => (a < b ? -1 : 1)));
}

const whole = (page: WholeBoard, me: string): CampaignBoard => ({
  project: page.project,
  runs: page.runs,
  board: page.board,
  people: page.people,
  canUndo: page.can_undo,
  canRedo: page.can_redo,
  me,
  // Both come with the files.
  elements: {},
  maybe: {},
});

export function withNews(before: CampaignBoard, news: BoardNews): CampaignBoard {
  const { board } = before;
  const { changes } = news;
  return {
    ...before,
    project: news.project ?? before.project,
    runs: news.runs ?? before.runs,
    people: news.people ?? before.people,
    canUndo: news.can_undo ?? before.canUndo,
    canRedo: news.can_redo ?? before.canRedo,
    board: {
      ...board,
      seq: news.seq,
      problems: merge(board.problems, changes.problems),
      nodes: merge(board.nodes, changes.nodes),
      links: merge(board.links, changes.links),
      paragraphs: merge(board.paragraphs, changes.paragraphs),
      proposals: merge(board.proposals, changes.proposals),
    },
  };
}

type Hear = { board: (page: WholeBoard) => void; changes: (news: BoardNews) => void };

/** Until the stream ends. Says whether anything came. */
const listen = (campaign: string, signal: AbortSignal, hear: Hear): Promise<boolean> =>
  new Promise((resolve) => {
    const source = new EventSource(`/api/campaigns/${encodeURIComponent(campaign)}/board`);
    let came = false;
    const end = () => {
      signal.removeEventListener("abort", end);
      source.close();
      resolve(came);
    };
    signal.addEventListener("abort", end);
    // It would try again by itself, but never says why, nor renews the login.
    source.addEventListener("error", end);
    source.addEventListener("board", ({ data }: MessageEvent<string>) => {
      came = true;
      hear.board(JSON.parse(data));
    });
    source.addEventListener("changes", ({ data }: MessageEvent<string>) => {
      hear.changes(JSON.parse(data));
    });
  });

/** Renews the login if it has to, and says who this is. Fails when the board isn't theirs. */
async function ask(campaign: string): Promise<string> {
  const { project } = await api.campaign(campaign);
  const [{ role }, { id }] = await Promise.all([api.project(project), api.me()]);
  if (role === "view") throw new ApiFailure("forbidden");
  return id;
}

const rest = (signal: AbortSignal) =>
  new Promise<void>((resolve) => {
    const end = () => {
      clearTimeout(timer);
      signal.removeEventListener("abort", end);
      resolve();
    };
    const timer = setTimeout(end, LIVE_TRIES);
    signal.addEventListener("abort", end);
  });

/** Keeps a board up to date until `signal`, and opens the stream again whenever it ends. `tell`
 *  hears why it can't, and null once it can. */
export async function followBoard(
  campaign: string,
  client: QueryClient,
  signal: AbortSignal,
  tell: (error: Error | null) => void,
): Promise<void> {
  const { queryKey } = boardQuery(campaign);
  const once = async () => {
    try {
      const me = await ask(campaign);
      const opened = performance.now();
      if (signal.aborted) return;
      const came = await listen(campaign, signal, {
        board: (page) => {
          client.setQueryData(queryKey, whole(page, me));
          tell(null);
        },
        changes: (news) => {
          client.setQueryData(queryKey, (before) => before && withNews(before, news));
        },
      });
      if (came && performance.now() - opened < LIVE_TRIES) {
        // The login is just about to end, so a new stream would end at once too.
        await rest(signal);
      }
      if (came || signal.aborted) return;
      throw new ApiFailure("unreachable");
    } catch (error) {
      if (signal.aborted) return;
      const why = error instanceof Error ? error : new Error(String(error));
      tell(why);
      if (isHidden(why)) client.removeQueries({ queryKey, exact: true });
      await rest(signal);
    }
  };
  // oxlint-disable-next-line no-await-in-loop -- one stream at a time
  while (!signal.aborted) await once();
}

/** No button leads to these yet, since `BOARD_PARTS` leaves them out. */
const notYet = () => Promise.reject(new ApiFailure("not_found"));

export const boardApi = (campaign: string, client: QueryClient): BoardApi => ({
  load: () => {
    const board = client.getQueryData(boardQuery(campaign).queryKey);
    return board ? Promise.resolve(board) : notYet();
  },
  change: notYet,
  undo: notYet,
  redo: notYet,
  accept: notYet,
  work: notYet,
  ask: notYet,
  stop: notYet,
  takeBackReconcile: notYet,
  connect: notYet,
  read: notYet,
  upload: notYet,
  fillIn: notYet,
  talk: notYet,
  say: notYet,
  history: notYet,
});
