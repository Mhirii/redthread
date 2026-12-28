import { create } from "zustand";

type BoardState = {
  /** The card that the keyboard is on, or that was clicked. */
  current: string | null;
  /** What is typed in the search field. */
  search: string;
  goTo: (card: string | null) => void;
  find: (search: string) => void;
  /** Another board starts without either. */
  reset: () => void;
};

const START = { current: null, search: "" };

/** What the person is looking at on the board. The run and "for you" are in the address instead,
 *  because those are worth sharing. */
export const useBoardState = create<BoardState>()((set) => ({
  ...START,
  goTo: (current) => {
    set({ current });
  },
  find: (search) => {
    set({ search });
  },
  reset: () => {
    set(START);
  },
}));
