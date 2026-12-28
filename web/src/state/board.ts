import { create } from "zustand";

type BoardState = {
  /** The card that the keyboard is on, or that was clicked. */
  current: string | null;
  /** Someone picked it, so what isn't connected to it fades. */
  picked: boolean;
  /** What is typed in the search field. */
  search: string;
  goTo: (card: string | null) => void;
  /** Null lets go of it, and stays where it is. */
  pick: (card: string | null) => void;
  find: (search: string) => void;
  /** Another board starts without either. */
  reset: () => void;
};

const START = { current: null, picked: false, search: "" };

/** What the person is looking at on the board. The run and "for you" are in the address instead,
 *  because those are worth sharing. */
export const useBoardState = create<BoardState>()((set) => ({
  ...START,
  goTo: (current) => {
    set({ current, picked: false });
  },
  pick: (card) => {
    set(card === null ? { picked: false } : { current: card, picked: true });
  },
  find: (search) => {
    set(search ? { search, picked: false } : { search });
  },
  reset: () => {
    set(START);
  },
}));
