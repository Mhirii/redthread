import { create } from "zustand";

/** In this browser only: how much room there is depends on the screen. */
const KEY = "redthread.whole-test";

function remembered(): boolean {
  try {
    return localStorage.getItem(KEY) !== "off";
  } catch {
    return true;
  }
}

type Strip = {
  /** The whole test is above the board. */
  isOpen: boolean;
  choose: (isOpen: boolean) => void;
};

export const useStrip = create<Strip>()((set) => ({
  isOpen: remembered(),
  choose: (isOpen) => {
    set({ isOpen });
    try {
      localStorage.setItem(KEY, isOpen ? "on" : "off");
    } catch {
      // Then it only lasts until the page is closed.
    }
  },
}));
