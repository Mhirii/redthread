/* The theme that is on. The server knows it for each person, and this browser remembers the last one,
   so that the first screen has it before anything else is here. That is why this doesn't use React. */
import { createStore } from "zustand/vanilla";

import type { Me } from "../generated/Me";

export type Theme = Me["theme"];

const KEY = "redthread.theme";
const THEMES: readonly Theme[] = ["casebook", "clean", "detective"];

function remembered(): Theme {
  try {
    const kept = localStorage.getItem(KEY);
    return THEMES.find((theme) => theme === kept) ?? "casebook";
  } catch {
    return "casebook";
  }
}

export const themeStore = createStore<{ theme: Theme }>()(() => ({ theme: remembered() }));

export function showTheme(theme: Theme) {
  document.documentElement.dataset["theme"] = theme;
  themeStore.setState({ theme });
  try {
    localStorage.setItem(KEY, theme);
  } catch {
    // Then the first screen looks as it always did.
  }
}

export function showLastTheme() {
  showTheme(themeStore.getState().theme);
}
