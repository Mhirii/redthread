/* Whether things move. The computer says so until the person chooses, in this browser only. Set
   before the first screen, so this doesn't use React. */
import { createStore } from "zustand/vanilla";

export const MOTIONS = ["system", "always", "never"] as const;
export type Motion = (typeof MOTIONS)[number];

const KEY = "redthread.motion";

function remembered(): Motion | null {
  try {
    const kept = localStorage.getItem(KEY);
    return MOTIONS.find((motion) => motion === kept) ?? null;
  } catch {
    return null;
  }
}

type State = {
  /** Null until the person chose. */
  chosen: Motion | null;
  /** The computer asks for less movement. */
  asked: boolean;
};

export const motionStore = createStore<State>()(() => ({
  chosen: remembered(),
  asked: false,
}));

/** Everything is simply there. */
export const isStill = ({ chosen, asked }: State) =>
  chosen === "never" || (chosen !== "always" && asked);

/** Nobody chose yet, so the board may say once why nothing moves. */
export const isUnanswered = ({ chosen, asked }: State) => asked && chosen === null;

export function chooseMotion(chosen: Motion) {
  motionStore.setState({ chosen });
  try {
    localStorage.setItem(KEY, chosen);
  } catch {
    // Then it only lasts until the page is closed.
  }
}

function show(state: State) {
  document.documentElement.dataset["motion"] = isStill(state) ? "none" : "full";
}

/** The style sheets go by it. */
export function followMotion() {
  const reduced = matchMedia("(prefers-reduced-motion: reduce)");
  const listen = () => {
    motionStore.setState({ asked: reduced.matches });
  };
  motionStore.subscribe(show);
  listen();
  reduced.addEventListener("change", listen);
}
