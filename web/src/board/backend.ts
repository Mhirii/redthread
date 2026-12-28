/* How the board's parts reach the server, and what they say when something changed. */
import { type QueryKey, useQuery, useQueryClient } from "@tanstack/react-query";
import { createContext, use } from "react";

import type { BoardApi, CampaignBoard, Undone } from "../api/board";
import type { Op } from "../generated/board/Op";
import { fill, text } from "../text/en";
import { whatWentWrong } from "../ui/Notice";
import { toast } from "../ui/toast";
import type { FileLook } from "./detail";

const { undo: UNDO, redo: REDO } = text.board;
const { saved } = text.board.panel;

export type Backend = {
  api: () => Promise<BoardApi>;
  /** Where the board is kept. What belongs to one card is kept below it. */
  key: QueryKey;
};

export const BoardBackend = createContext<Backend | null>(null);

function useBackend(): Backend {
  const backend = use(BoardBackend);
  if (!backend) throw new Error("the board has no backend");
  return backend;
}

/** Its button would take back something newer, so it goes with the next change. */
let lastToast = () => {};

function say(message: string, action?: { label: string; run: () => void }) {
  lastToast();
  lastToast = toast(action ? { message, actions: [action] } : { message });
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

export type Actions = {
  /** One action, taken back in one step. Says whether it worked. */
  change: (ops: readonly Op[], message: string, canUndo?: boolean) => Promise<boolean>;
  undo: () => void;
  redo: () => void;
  /** Their IDs, or null when one couldn't be kept. */
  upload: (files: readonly File[]) => Promise<string[] | null>;
  /** Null when the AI couldn't read it. */
  fillIn: (evidence: string) => Promise<{ campaign: CampaignBoard; better: string | null } | null>;
};

export function useActions(): Actions {
  const { api, key } = useBackend();
  const client = useQueryClient();
  const show = (campaign: CampaignBoard) => {
    client.setQueryData(key, campaign);
    void client.invalidateQueries({ queryKey: [...key, "history"] });
  };
  const take = (way: "undo" | "redo") => {
    const back = way === "undo";
    void attempt(async () => {
      const done: Undone = await (await api())[way]();
      if ("campaign" in done) {
        show(done.campaign);
        const cards = done.changed.flatMap((id) => done.campaign.board.nodes[id] ?? []);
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
      } else if (done.refused === "public") say(saved.isPublic);
      else say(back ? saved.nothingToUndo : saved.nothingToRedo);
    });
  };
  return {
    change: (ops, message, canUndo = true) =>
      attempt(async () => {
        const backend = await api();
        show(await backend.change(ops));
        const undo = {
          label: UNDO,
          run: () => {
            take("undo");
          },
        };
        say(message, canUndo ? undo : undefined);
      }),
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
        ids.push(...(await Promise.all(files.map((file) => backend.upload(file)))));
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

export function useHistory(card: string) {
  const { api, key } = useBackend();
  return useQuery({
    queryKey: [...key, "history", card],
    queryFn: async () => (await api()).history(card),
  });
}

export function useTalk(card: string) {
  const { api, key } = useBackend();
  const client = useQueryClient();
  const queryKey = [...key, "talk", card];
  const talk = useQuery({ queryKey, queryFn: async () => (await api()).talk(card) });
  return {
    talk,
    say: async (body: string) => {
      client.setQueryData(queryKey, await (await api()).say(card, body));
    },
  };
}

export { useBackend };
