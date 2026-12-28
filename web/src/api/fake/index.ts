/* A backend that lives in memory, for the demo. A reload starts over. It holds made-up data only,
   and goes away piece by piece as the real one is built. */
import type { BoardApi } from "../board";

export const DEMOS = ["checkout", "incidents"] as const;
export type Demo = (typeof DEMOS)[number];

const demos: Record<Demo, () => Promise<BoardApi>> = {
  checkout: async () => {
    const { checkout } = await import("./checkout");
    return { load: () => Promise.resolve(checkout()) };
  },
  incidents: async () => {
    const { incidents } = await import("./incidents");
    return { load: () => Promise.resolve(incidents()) };
  },
};

export const fakeApi = (demo: Demo) => demos[demo]();
