import { create } from "zustand";

import { isStill, motionStore } from "./motion";

/** In this browser only: it depends on the computer, not on the person. */
const KEY = "redthread.low-effects";

function remembered(): boolean | null {
  try {
    const kept = localStorage.getItem(KEY);
    return kept === null ? null : kept === "on";
  } catch {
    return null;
  }
}

type Effects = {
  /** What the person switched it to. Null until they do. */
  chosen: boolean | null;
  /** Nothing moves, as the computer or the person wants it. */
  calm: boolean;
  /** Frames took too long. */
  slow: boolean;
  /** Threads can't be drawn hanging, mostly for lack of WebGL. */
  unable: boolean;
  choose: (low: boolean) => void;
  foundSlow: () => void;
  foundUnable: () => void;
};

export const useEffects = create<Effects>()((set) => ({
  chosen: remembered(),
  calm: isStill(motionStore.getState()),
  slow: false,
  unable: false,
  choose: (chosen) => {
    set({ chosen });
    try {
      localStorage.setItem(KEY, chosen ? "on" : "off");
    } catch {
      // Then it only lasts until the page is closed.
    }
  },
  foundSlow: () => {
    set({ slow: true });
  },
  foundUnable: () => {
    set({ unable: true });
  },
}));

motionStore.subscribe((state) => {
  useEffects.setState({ calm: isStill(state) });
});

/** Plain curves, and nothing that moves or costs time. */
export const isLow = ({ chosen, calm, slow, unable }: Effects) =>
  unable || (chosen ?? (calm || slow));
