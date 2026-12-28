import { useStore } from "zustand";

import { themeStore } from "../state/theme";

const PARTS = [
  ["X", 10],
  ["IX", 9],
  ["V", 5],
  ["IV", 4],
  ["I", 1],
] as const;

function roman(number: number): string {
  let left = number;
  let result = "";
  for (const [letters, worth] of PARTS) {
    while (left >= worth) {
      result += letters;
      left -= worth;
    }
  }
  return result;
}

/** Writes the number of a file: as "VIII", or as "8" where the board has no decoration. */
export function useNumeral(): (number: number) => string {
  return useStore(themeStore, ({ theme }) => (theme === "clean" ? String : roman));
}
