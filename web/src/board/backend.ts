/* How the board's parts reach the server, and what they say when something changed. */
import {
  type QueryKey,
  queryOptions,
  skipToken,
  useQuery,
  useQueryClient,
} from "@tanstack/react-query";
import { createContext, use, useEffect, useEffectEvent, useRef } from "react";

import type {
  BoardApi,
  CampaignBoard,
  CurveChoice,
  Parts,
  Question,
  Undone,
  Work,
} from "../api/board";
import type { AnalysisResult } from "../generated/analysis/AnalysisResult";
import type { Board } from "../generated/board/Board";
import type { Op } from "../generated/board/Op";
import type { TimeWindow } from "../generated/board/TimeWindow";
import type { InTheWay } from "../generated/InTheWay";
import { fill, text } from "../text/en";
import { CONNECTED_ASKS, ELEMENTS_LAST, WORK_LOOKS } from "../theme/times";
import { whatWentWrong } from "../ui/Notice";
import { toast } from "../ui/toast";
import { type FileLook, filesOf, nameOf } from "./detail";
import { MOST_CARDS } from "./hands";
import { isWorking } from "./jobs";

const { undo: UNDO, redo: REDO } = text.board;
const { saved } = text.board.panel;

export type Backend = {
  api: () => Promise<BoardApi>;
  /** Where the board is kept. What belongs to one card is kept below it. */
  key: QueryKey;
  parts: Parts;
};

export const BoardBackend = createContext<Backend | null>(null);

function useBackend(): Backend {
  const backend = use(BoardBackend);
  if (!backend) throw new Error("the board has no backend");
  return backend;
}

/** Its button would take back something newer, so it goes with the next change. */
let lastToast = () => {};

type Press = { label: string; run: () => void };

function say(message: string, action?: Press, other?: Press) {
  lastToast();
  const actions = action && other ? { actions: [action, other] as [Press, Press] } : null;
  lastToast = toast(
    actions ? { message, ...actions } : action ? { message, actions: [action] } : { message },
  );
}

async function attempt(work: () => Promise<void>): Promise<boolean> {
  try {
    await work();
    return true;
  } catch (error) {
    say(whatWentWrong(error instanceof Error ? error : new Error(String(error))));
    return false;
  }
}

/** What stands in the way, as someone would call it. */
function nameOfItem(board: Board, { kind, id }: InTheWay): string {
  const { content } = board.nodes[id] ?? {};
  if (kind === "node") return content?.title || content?.body || saved.items.node;
  return (kind === "problem" && board.problems[id]?.name.text) || saved.items[kind];
}

function whyNot(
  { refused, inTheWay }: Exclude<Undone, { campaign: CampaignBoard }>,
  campaign: CampaignBoard | undefined,
  back: boolean,
): string {
  if (refused === "nothing") return back ? saved.nothingToUndo : saved.nothingToRedo;
  const by = inTheWay?.by;
  if (campaign && by && (refused === "changed" || refused === "needed")) {
    const who = by.type === "person" ? nameOf(campaign, by.user) : text.board.panel.history.ai;
    const line = refused === "changed" ? saved.changedBy : saved.neededBy;
    return fill(line, { who, item: nameOfItem(campaign.board, inTheWay) });
  }
  return saved.stays[refused];
}

export type Actions = {
  /** One action, taken back in one step. Says whether it worked. What an undo can't take back can
   *  have a button of its own. */
  change: (ops: readonly Op[], message: string, canUndo?: boolean | Press) => Promise<boolean>;
  /** A yes to suggestions makes their changes. */
  decide: (
    proposals: readonly string[],
    accepted: boolean,
    message: string,
    canUndo?: boolean,
    /** Offers to say why, after a no. */
    onWhy?: () => void,
  ) => Promise<boolean>;
  /** Says whether all of a Reconcile could be taken back. */
  takeBackReconcile: (message: string) => Promise<boolean>;
  undo: () => void;
  redo: () => void;
  /** Their IDs, or null when one couldn't be kept. */
  upload: (files: readonly { file: File; run: string | null }[]) => Promise<string[] | null>;
  /** Null when the AI couldn't read it. */
  fillIn: (evidence: string) => Promise<{ campaign: CampaignBoard; better: string | null } | null>;
};

export function useActions(): Actions {
  const { api, key } = useBackend();
  const client = useQueryClient();
  const show = (campaign: CampaignBoard) => {
    client.setQueryData(key, campaign);
    void client.invalidateQueries({ queryKey: [...key, "history"] });
    void client.invalidateQueries({ queryKey: [...key, "report"] });
  };
  const take = (way: "undo" | "redo") => {
    const back = way === "undo";
    void attempt(async () => {
      const before = client.getQueryData<CampaignBoard>(key)?.board.nodes;
      const done: Undone = await (await api())[way]();
      if ("campaign" in done) {
        show(done.campaign);
        // One that was added is only on the board before.
        const cards = done.changed.flatMap(
          (id) => done.campaign.board.nodes[id] ?? before?.[id] ?? [],
        );
        // One of several would say too little.
        const [card] = cards.length === 1 ? cards : [];
        const name = card?.content.title || card?.content.body;
        const line = back ? saved.undone : saved.redone;
        // It may be another card than the opened one.
        say(name ? fill(saved.which, { line, card: name }) : line, {
          label: back ? REDO : UNDO,
          run: () => {
            take(back ? "redo" : "undo");
          },
        });
      } else say(whyNot(done, client.getQueryData<CampaignBoard>(key), back));
    });
  };
  const sayDone = (message: string, canUndo: boolean, onWhy?: () => void) => {
    const undo = {
      label: UNDO,
      run: () => {
        take("undo");
      },
    };
    const why = onWhy && { label: text.board.review.why.say, run: onWhy };
    if (why && canUndo) say(message, why, undo);
    else say(message, why ?? (canUndo ? undo : undefined));
  };
  return {
    change: (ops, message, canUndo = true) =>
      attempt(async () => {
        const backend = await api();
        show(await backend.change(ops));
        if (typeof canUndo === "boolean") sayDone(message, canUndo);
        else say(message, canUndo);
      }),
    decide: (proposals, accepted, message, canUndo = true, onWhy) =>
      attempt(async () => {
        const backend = await api();
        const denials = proposals.map((id): Op => ({
          type: "decide_proposal",
          id,
          accepted: false,
        }));
        show(await (accepted ? backend.accept(proposals) : backend.change(denials)));
        sayDone(message, canUndo, onWhy);
      }),
    takeBackReconcile: async (message) => {
      let taken = false;
      await attempt(async () => {
        const done = await (await api()).takeBackReconcile();
        if ("campaign" in done) {
          show(done.campaign);
          void client.invalidateQueries({ queryKey: [...key, "work"] });
          say(message);
          taken = true;
        } else say(whyNot(done, client.getQueryData<CampaignBoard>(key), true));
      });
      return taken;
    },
    undo: () => {
      take("undo");
    },
    redo: () => {
      take("redo");
    },
    upload: async (files) => {
      const ids: string[] = [];
      const kept = await attempt(async () => {
        const backend = await api();
        ids.push(...(await Promise.all(files.map(({ file, run }) => backend.upload(file, run)))));
      });
      return kept ? ids : null;
    },
    fillIn: async (evidence) => {
      try {
        const done = await (await api()).fillIn(evidence);
        show(done.campaign);
        return done;
      } catch (error) {
        say(whatWentWrong(error instanceof Error ? error : new Error(String(error))));
        return null;
      }
    },
  };
}

export const readingQuery = (
  { api, key }: Backend,
  { id, version }: Pick<FileLook, "id" | "version">,
) => ({
  queryKey: [...key, "reading", id, version],
  queryFn: async () => (await api()).read(id),
  staleTime: Infinity,
});

export const useReading = (file: Pick<FileLook, "id" | "version">) =>
  useQuery(readingQuery(useBackend(), file));

/** Those of the run that a card is about. */
export function useCurves(run: string | null, time: TimeWindow | null) {
  const { api, key, parts } = useBackend();
  return useQuery({
    queryKey: [...key, "curves", run, time],
    queryFn: run && parts.files ? async () => (await api()).curves(run, time) : skipToken,
  });
}

/** The run of a card that has more in its stack than a fan has cards for. */
function runOfMany(campaign: CampaignBoard, card: string | null): string | null {
  const kind = card ? campaign.board.nodes[card]?.content.kind : undefined;
  if (!card || kind?.type !== "symptom" || kind.consequences.length === 0) return null;
  const all = kind.consequences.length + filesOf(campaign, card).length;
  return all > MOST_CARDS ? kind.run : null;
}

const elementsQuery = ({ api, key, parts }: Backend, run: string | null) =>
  queryOptions({
    queryKey: [...key, "elements", run],
    staleTime: ELEMENTS_LAST,
    queryFn: run && parts.files ? async () => (await api()).elements(run) : skipToken,
  });

const NONE: AnalysisResult["elements"] = [];

/** What puts the requests of a card under their user actions. Empty until it is there. */
export function useElements(campaign: CampaignBoard, card: string | null) {
  return useQuery(elementsQuery(useBackend(), runOfMany(campaign, card))).data ?? NONE;
}

/** Loads it when the mouse reaches a card, before its stack fans out. */
export function useElementsAhead(campaign: CampaignBoard): (card: string) => void {
  const backend = useBackend();
  const client = useQueryClient();
  return (card) => {
    const run = runOfMany(campaign, card);
    // Whoever has no result has no groups either.
    if (run) void client.prefetchQuery(elementsQuery(backend, run));
  };
}

export function useCurve(run: string, choice: CurveChoice) {
  const { api, key } = useBackend();
  return useQuery({
    queryKey: [...key, "curve", run, choice],
    queryFn: async () => (await api()).curve(run, choice),
  });
}

export function useHistory(card: string) {
  const { api, key } = useBackend();
  return useQuery({
    queryKey: [...key, "history", card],
    queryFn: async () => (await api()).history(card),
  });
}

export function useTalk(card: string) {
  const { api, key, parts } = useBackend();
  const client = useQueryClient();
  const queryKey = [...key, "talk", card];
  const talk = useQuery({
    queryKey,
    queryFn: async () => (await api()).talk(card),
    enabled: parts.talk,
  });
  return {
    talk,
    say: async (body: string) => {
      client.setQueryData(queryKey, await (await api()).say(card, body));
      return true;
    },
  };
}

export function useWork() {
  const { api, key, parts } = useBackend();
  const client = useQueryClient();
  const queryKey = [...key, "work"];
  const { data } = useQuery({
    queryKey,
    queryFn: async () => (await api()).work(),
    enabled: parts.ai,
    staleTime: Infinity,
    refetchInterval: ({ state }) => {
      // The demo has no stream that says when to look.
      if (parts.connect) return state.data?.jobs.some(isWorking) ? WORK_LOOKS : false;
      return CONNECTED_ASKS;
    },
  });
  const take = (next: (backend: BoardApi) => Promise<Work>, message: string | null) =>
    attempt(async () => {
      client.setQueryData(queryKey, await next(await api()));
      if (message) say(message);
    });
  return {
    work: data,
    ask: async (question: Question, message: string | null) => {
      const asked = await take((backend) => backend.ask(question), message);
      void client.invalidateQueries({ queryKey: [...key, "talk"] });
      return asked;
    },
    stop: (request: string, message: string) => take((backend) => backend.stop(request), message),
    connect: (connected: boolean) => take((backend) => backend.connect(connected), null),
  };
}

/** Fetches what the work changed, and says what was found. */
export function useFinished(
  work: Work | undefined,
  seq: number,
  found: (job: Work["jobs"][number]) => { line: string; action?: Press } | null,
) {
  const { key } = useBackend();
  const client = useQueryClient();
  const isNewer = work !== undefined && work.seq > seq;
  useEffect(() => {
    if (!isNewer) return;
    void client.invalidateQueries({ queryKey: key, exact: true });
    void client.invalidateQueries({ queryKey: [...key, "report"] });
  }, [isNewer, client, key]);
  const finished = work?.jobs.filter(({ result }) => result !== null);
  const ids = finished?.map(({ request }) => request.id).join(" ");
  const known = useRef<Set<string> | null>(null);
  const onFinished = useEffectEvent(() => {
    const before = known.current;
    known.current = finished ? new Set(finished.map(({ request }) => request.id)) : null;
    // Not what was done before the board was opened.
    const news = before ? finished?.filter(({ request }) => !before.has(request.id)) : null;
    if (!news?.length) return;
    void client.invalidateQueries({ queryKey: [...key, "talk"] });
    for (const { line, action } of news.flatMap((job) => found(job) ?? [])) say(line, action);
  });
  useEffect(() => {
    onFinished();
    // oxlint-disable-next-line react/exhaustive-effect-dependencies -- once more is finished
  }, [ids]);
}

const nothing = () => null;

/** For a page that shows the board's cards but not the work on them. */
export function useFollowWork(seq: number) {
  const { work } = useWork();
  useFinished(work, seq, nothing);
}

export { useBackend };
