/* The board of a campaign, from the server. One stream brings all of it, and then every change.
   What this person changes shows at once, on top of that. */
import { type QueryClient, queryOptions, skipToken } from "@tanstack/react-query";

import type { AgentWork } from "../generated/AgentWork";
import type { AskAgent } from "../generated/AskAgent";
import type { BoardNews } from "../generated/BoardNews";
import type { WholeBoard } from "../generated/WholeBoard";
import { LIVE_TRIES } from "../theme/times";
import { apply, OutOfStep } from "../board/apply";
import { newId } from "../board/ids";
import type { Op } from "../generated/board/Op";
import type { OpRecord } from "../generated/board/OpRecord";
import { runName } from "../board/look";
import type { ReconcileFact } from "../generated/board/ReconcileFact";
import type { Run } from "../generated/Run";
import type { BoardApi, CampaignBoard, Fact, Parts, Undone, UndoRefusal, Work } from "./board";
import { ApiFailure, type Failure } from "./client";
import { api } from "./index";
import { hasCurves, isHidden } from "./queries";
import { timeOf } from "../ui/readResult";
import { asItComes } from "./forms";
import { inLocalTime } from "./reading";
import { AT_ONCE, createTurns, PICTURE_NAME, sendFile } from "./sendFile";

/** What the server has so far. A client only looks. */
export const partsFor = ({ project }: CampaignBoard): Parts => {
  const isTeam = project.role !== "view";
  return {
    change: isTeam,
    read: isTeam,
    files: isTeam,
    fills: false,
    ai: isTeam,
    reconcile: isTeam,
    takeBackReconcile: false,
    connect: false,
    talk: isTeam,
    history: true,
  };
};

/** Nothing asks for it. `openBoard` writes it. */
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
  causes: page.causes,
  people: page.people,
  canUndo: page.can_undo,
  canRedo: page.can_redo,
  me,
  // Comes with the files.
  maybe: {},
});

export function withNews(before: CampaignBoard, news: BoardNews): CampaignBoard {
  const { board } = before;
  const { changes } = news;
  return {
    ...before,
    project: news.project ?? before.project,
    runs: news.runs ?? before.runs,
    causes: news.causes ?? before.causes,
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
  const [{ id }] = await Promise.all([api.me(), api.campaign(campaign)]);
  return id;
}

const sleep = (time: number, signal?: AbortSignal) =>
  new Promise<void>((resolve) => {
    const end = () => {
      clearTimeout(timer);
      signal?.removeEventListener("abort", end);
      resolve();
    };
    const timer = setTimeout(end, time);
    signal?.addEventListener("abort", end);
  });

const turns = createTurns(AT_ONCE);

/** The server goes by the ending, and the browser by the content. */
const pictureName = ({ name, type }: File) =>
  PICTURE_NAME.test(name) ? name : `picture.${type.replace("image/", "")}`;

/** No button leads to these yet, since `partsFor` leaves them out. */
const notYet = () => Promise.reject(new ApiFailure("not_found"));

function factOf(fact: ReconcileFact, runs: readonly Run[]): Fact[] {
  if (fact.type === "gone") return [{ ...fact, cards: [fact.card] }];
  if (fact.type !== "run") return [fact];
  const run = runs.find(({ id }) => id === fact.run);
  return run ? [{ type: "run", name: runName(run), number: run.number }] : [];
}

/** The board itself comes over the stream. */
const workOf = (work: AgentWork, { runs }: CampaignBoard): Work => ({
  ...work,
  seq: 0,
  news: runs.filter(({ id }) => work.news.includes(id)),
  reconciled: work.reconciled && {
    facts: work.reconciled.facts.flatMap((fact) => factOf(fact, runs)),
    proposals: work.reconciled.proposals,
    undone: work.reconciled.is_undone,
  },
});

const UNDO_REFUSALS: Partial<Record<Failure, UndoRefusal>> = {
  nothing_to_undo: "nothing",
  public_now: "public",
  changed_since: "changed",
  needed_by: "needed",
  hidden_in_the_way: "hidden",
};

/** Again after a lost answer. It is the same batch, so it is done once. */
async function send<T>(request: () => Promise<T>): Promise<T> {
  try {
    return await request();
  } catch (error) {
    if (!(error instanceof ApiFailure) || error.code !== "unreachable") throw error;
    await sleep(LIVE_TRIES);
    return request();
  }
}

/** What this person changed, until the stream has it or the server refuses it. */
type Change = {
  batch: string;
  ops: readonly Op[];
  at: number;
  /** Where the server put it, once it said so. */
  seq: number | null;
};

/** Leaves out one that no longer fits, because the server has the last word on it. */
function onTop(campaign: CampaignBoard, change: Change): CampaignBoard {
  let { board } = campaign;
  try {
    for (const op of change.ops) {
      const record: OpRecord = {
        format: 5,
        campaign: "",
        seq: board.seq + 1,
        at: change.at,
        actor: { type: "person", user: campaign.me },
        batch: change.batch,
        batch_kind: { type: "change" },
        from_proposal: null,
        op,
      };
      board = apply(board, record) ?? board;
    }
  } catch (error) {
    if (error instanceof OutOfStep) return campaign;
    throw error;
  }
  board = { ...board, links: merge(board.links, {}) };
  return { ...campaign, board, canUndo: true, canRedo: false };
}

export type OpenBoard = {
  api: BoardApi;
  /** Keeps it up to date until `signal`, and opens the stream again whenever it ends. `tell` hears
   *  why it can't, and null once it can. */
  follow: (signal: AbortSignal, tell: (error: Error | null) => void) => Promise<void>;
};

export function openBoard(campaign: string, client: QueryClient): OpenBoard {
  const { queryKey } = boardQuery(campaign);
  /** As the stream last had it. */
  let known: CampaignBoard | null = null;
  let changes: readonly Change[] = [];
  /** Those who wait for a position. */
  const waiting = new Set<() => void>();

  /** One after the other, also when the answer to one is lost. Each can build on the one before. */
  let last: Promise<unknown> = Promise.resolve();
  let unasked: AskAgent | null = null;
  let unsaid: { card: string; message: { id: string; body: string } } | null = null;
  const inTurn = <T>(request: () => Promise<T>): Promise<T> => {
    const mine = last.then(async () => send(request));
    last = mine.catch(() => null);
    return mine;
  };

  const show = () => {
    if (!known) return;
    const { seq } = known.board;
    changes = changes.filter((change) => change.seq === null || change.seq > seq);
    client.setQueryData(queryKey, changes.reduce(onTop, known));
    for (const look of waiting) look();
  };
  const now = (): CampaignBoard => {
    const board = client.getQueryData(queryKey);
    if (!board) throw new ApiFailure("unreachable");
    return board;
  };
  /** Until the stream is there, or for a moment if it isn't live. */
  const reach = (seq: number) =>
    new Promise<void>((resolve) => {
      const end = () => {
        clearTimeout(timer);
        waiting.delete(look);
        resolve();
      };
      const look = () => {
        if ((known?.board.seq ?? 0) >= seq) end();
      };
      const timer = setTimeout(end, LIVE_TRIES);
      waiting.add(look);
      look();
    });
  const step = async (way: "undo" | "redo"): Promise<Undone> => {
    const batch = newId();
    const before = now().board;
    try {
      const { seq, changes: different } = await inTurn(async () => api.step(campaign, way, batch));
      await reach(seq);
      const changed = [different.nodes, different.links, different.problems].flatMap(Object.keys);
      // One that was added is only on the board before.
      const cards = changed.filter((id) => now().board.nodes[id] ?? before.nodes[id]);
      return { campaign: now(), changed: [...new Set([...cards, ...changed])] };
    } catch (error) {
      const refused = error instanceof ApiFailure && UNDO_REFUSALS[error.code];
      if (!refused) throw error;
      return { refused, inTheWay: error.inTheWay };
    }
  };

  const board: BoardApi = {
    load: () => Promise.resolve().then(now),
    change: async (ops) => {
      const change: Change = { batch: newId(), ops, at: Date.now(), seq: null };
      changes = [...changes, change];
      show();
      try {
        const { batch } = change;
        change.seq = (
          await inTurn(async () => api.changeBoard(campaign, { batch, ops: [...ops] }))
        ).seq;
      } catch (error) {
        changes = changes.filter((one) => one !== change);
        show();
        throw error;
      }
      show();
      return now();
    },
    accept: async (proposals) => {
      const body = { batch: newId(), accept: [...proposals] };
      const { seq } = await inTurn(async () => api.changeBoard(campaign, body));
      await reach(seq);
      return now();
    },
    undo: async () => step("undo"),
    redo: async () => step("redo"),
    work: async () => workOf(await api.work(campaign), now()),
    ask: async ({ kind, prompt, card }) => {
      if (kind === "reconcile") {
        const batch = newId();
        await inTurn(async () => api.reconcile(campaign, { batch }));
        const work = await api.work(campaign);
        await client.invalidateQueries({ queryKey: [...queryKey, "history"] });
        return workOf(work, now());
      }
      if (card === null) return notYet();
      // As with what is said: the same one again when nobody knows whether it was kept.
      if (unasked?.kind !== kind || unasked.card !== card || unasked.prompt !== prompt) {
        unasked = { id: newId(), kind, card, prompt };
      }
      const question = unasked;
      const work = await inTurn(async () => api.ask(campaign, question));
      unasked = null;
      return workOf(work, now());
    },
    stop: async (request) => workOf(await inTurn(async () => api.stop(campaign, request)), now()),
    takeBackReconcile: notYet,
    connect: notYet,
    read: async (card) => {
      // A card shows before the server has it.
      await last;
      const reading = await api.reading(campaign, card);
      if (reading.type !== "picture") return inLocalTime(reading);
      return { type: "picture", src: await api.content(reading.file) };
    },
    curves: async (run, time) => {
      const { files } = await api.run(run);
      const read = files.filter(hasCurves);
      if (read.length === 0) return [];
      const { result } = time ? { result: null } : await api.analysis(run);
      const ofRun = result && result.phases.length > 0 ? timeOf(result) : null;
      return read.flatMap(({ id, name, outcome }) => {
        if (outcome?.kind !== "metrics" || outcome.first === null || outcome.last === null)
          return [];
        const window = time ?? ofRun ?? { start: outcome.first, end: outcome.last };
        return outcome.columns.map((column) => ({ file: id, from: name, column, window }));
      });
    },
    elements: async (run) => (await api.analysis(run)).result?.elements ?? [],
    curve: async (run, { file, column, window }) => {
      const curves = await api.metrics(run, window);
      const points = curves.find((one) => one.file === file && one.name === column)?.points ?? [];
      if (points.length === 0) return { type: "missing" };
      return { type: "drawing", drawing: { kind: "curve", points, limit: null, unit: "" } };
    },
    upload: async (file, run) => {
      const newest = now().runs.toSorted((a, b) => b.number - a.number)[0];
      const into = run ?? newest?.id;
      if (!into) throw new ApiFailure("not_found");
      const name = pictureName(file);
      const body = { name, size: file.size, injector: null, settings: asItComes };
      const announced = await api.announceFile(into, body);
      await sendFile(api, announced, file, turns, () => {});
      return announced.id;
    },
    fillIn: notYet,
    talk: async (card) => api.messages(campaign, card),
    say: async (card, body) => {
      // The same one again when nobody knows whether it was kept.
      if (unsaid?.card !== card || unsaid.message.body !== body) {
        unsaid = { card, message: { id: newId(), body } };
      }
      const { message } = unsaid;
      const said = await inTurn(async () => api.say(campaign, card, message));
      unsaid = null;
      return said;
    },
    history: async (card) => api.cardHistory(campaign, card),
  };

  /** Of the card that is open, or what the AI does. */
  const loadAgain = (...what: ["talk" | "history" | "work", string?]) =>
    void client.invalidateQueries({ queryKey: [...queryKey, ...what] });

  const follow: OpenBoard["follow"] = async (signal, tell) => {
    const once = async () => {
      try {
        const me = await ask(campaign);
        const opened = performance.now();
        if (signal.aborted) return;
        const came = await listen(campaign, signal, {
          board: (page) => {
            known = whole(page, me);
            show();
            tell(null);
            // Something may have been said while there was no stream.
            loadAgain("talk");
            loadAgain("history");
            loadAgain("work");
          },
          changes: (news) => {
            known = known && withNews(known, news);
            show();
            loadAgain("history");
            for (const card of news.talk) loadAgain("talk", card);
            if (news.work) loadAgain("work");
          },
        });
        if (came && performance.now() - opened < LIVE_TRIES) {
          // The login is just about to end, so a new stream would end at once too.
          await sleep(LIVE_TRIES, signal);
        }
        if (came || signal.aborted) return;
        throw new ApiFailure("unreachable");
      } catch (error) {
        if (signal.aborted) return;
        const why = error instanceof Error ? error : new Error(String(error));
        tell(why);
        if (isHidden(why)) {
          known = null;
          client.removeQueries({ queryKey, exact: true });
        }
        await sleep(LIVE_TRIES, signal);
      }
    };
    // oxlint-disable-next-line no-await-in-loop -- one stream at a time
    while (!signal.aborted) await once();
  };
  return { api: board, follow };
}
