/* A backend that lives in memory, for the demo. A reload starts over. It holds made-up data only,
   and goes away piece by piece as the real one is built. */
import type { BoardApi, Parts } from "../board";
import type { ReportApi } from "../report";
import { inMemory } from "./memory";

export const DEMOS = ["checkout", "incidents"] as const;
export type Demo = (typeof DEMOS)[number];

/** The demo has all of it. */
export const DEMO_PARTS: Parts = {
  change: true,
  read: true,
  files: true,
  fills: true,
  ai: true,
  reconcile: true,
  takeBackReconcile: true,
  connect: true,
  talk: true,
  history: true,
};

const demos: Record<Demo, () => Promise<BoardApi>> = {
  checkout: async () => {
    const { checkoutStart } = await import("./checkout");
    return inMemory(checkoutStart());
  },
  incidents: async () => {
    const { incidents } = await import("./incidents");
    return inMemory({ campaign: incidents() });
  },
};

const started = new Map<Demo, Promise<BoardApi>>();

/** The same one each time, so that what was done to a board is still there. */
export function fakeApi(demo: Demo): Promise<BoardApi> {
  const known = started.get(demo) ?? demos[demo]();
  started.set(demo, known);
  return known;
}

let report: Promise<ReportApi> | null = null;

/** Only the checkout has measurements to report. */
export function fakeReport(): Promise<ReportApi> {
  report ??= import("./report").then(({ reportOf }) =>
    reportOf(async () => {
      const board = await fakeApi("checkout");
      return board.load();
    }),
  );
  return report;
}
