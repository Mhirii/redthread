import { create } from "zustand";

export type PanelTab = "evidence" | "discussion" | "history";

/** A card in the panel beside the board. */
export type Opened = {
  card: string;
  tab: PanelTab;
  /** The file that is drawn large. Null is the first one. */
  file: string | null;
  /** Then the panel takes the focus. */
  byKey: boolean;
  /** Counts up each time, also for the card that is open already. */
  time: number;
};

type BoardState = {
  /** The card that the keyboard is on, or that was clicked. */
  current: string | null;
  opened: Opened | null;
  /** The card whose files are fanned out. */
  fan: { card: string; byKey: boolean } | null;
  /** The card that is being connected to another one. */
  linking: string | null;
  /** What is typed in the search field. */
  search: string;
  goTo: (card: string | null) => void;
  open: (card: string, how: { byKey: boolean; file?: string }) => void;
  /** Stays on the card. */
  close: () => void;
  showTab: (tab: PanelTab) => void;
  showFile: (file: string) => void;
  spread: (fan: BoardState["fan"]) => void;
  find: (search: string) => void;
  link: (from: string | null) => void;
  /** Another board starts without any of it. */
  reset: () => void;
};

const START = { current: null, opened: null, fan: null, linking: null, search: "" };

/** What the person is looking at on the board. The run and "for you" are in the address instead,
 *  because those are worth sharing. */
export const useBoardState = create<BoardState>()((set) => ({
  ...START,
  goTo: (current) => {
    set({ current });
  },
  open: (card, { byKey, file }) => {
    set(({ opened }) => ({
      current: card,
      fan: null,
      opened: { card, tab: "evidence", file: file ?? null, byKey, time: (opened?.time ?? 0) + 1 },
    }));
  },
  close: () => {
    set({ opened: null });
  },
  showTab: (tab) => {
    set(({ opened }) => ({ opened: opened && { ...opened, tab } }));
  },
  showFile: (file) => {
    set(({ opened }) => ({ opened: opened && { ...opened, file, tab: "evidence" } }));
  },
  spread: (fan) => {
    set(fan ? { fan, current: fan.card } : { fan });
  },
  find: (search) => {
    set(search ? { search, opened: null } : { search });
  },
  link: (linking) => {
    // Both cards have to be seen.
    set(linking ? { linking, current: linking, opened: null, fan: null } : { linking });
  },
  reset: () => {
    set(START);
  },
}));
