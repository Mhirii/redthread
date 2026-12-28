/* The made-up run of the "New run" page: the checkout after its fix. */
import type { Slas } from "../../generated/analysis/Slas";
import type { Points, RunResults } from "../results";

const MINUTE = 60_000;
const LASTS = 60 * MINUTE;
const EVERY = 12_000;
const USERS = 1_500;
const KB = 1_000;
const MB = 1_000 * KB;

/** Points of a curve: the minute, and the value there. Between two it is straight. */
type Curve = readonly (readonly [number, number])[];

const users: Curve = [
  [0, 0],
  [7.2, USERS],
  [56, USERS],
  [60, 0],
];
const p90: Curve = [
  [0, 3_100],
  [1, 2_460],
  [2.2, 1_920],
  [3.6, 1_490],
  [5.4, 1_120],
  [7.2, 900],
  [8.6, 820],
  [9, 1_100],
  [41, 1_110],
  [41.4, 2_300],
  [41.8, 1_110],
  [55.8, 1_100],
  [56, 800],
  [60, 800],
];
const failed: Curve = [
  [0, 0.0133],
  [3, 0.002],
  [7.2, 0.0008],
  [41, 0.0008],
  [41.2, 0.241],
  [41.8, 0.0008],
  [60, 0.0008],
];

function valueAt(curve: Curve, minute: number): number {
  const after = curve.findIndex(([at]) => at >= minute);
  const [end, start] = [curve[after] ?? curve.at(-1), curve[after - 1]];
  if (!end) return 0;
  if (!start) return end[1];
  return start[1] + ((minute - start[0]) / (end[0] - start[0])) * (end[1] - start[1]);
}

/** A little unrest while everybody is there. */
const unrest = (minute: number) =>
  minute > 9 && minute < 55.8 ? 60 * Math.sin(minute * 1.7) + 35 * Math.sin(minute * 4.1) : 0;

function measured(): Points {
  const at = Array.from({ length: LASTS / EVERY + 1 }, (_, index) => index * EVERY);
  const minutes = at.map((time) => time / MINUTE);
  return {
    at,
    users: minutes.map((minute) => Math.round(valueAt(users, minute))),
    p90: minutes.map((minute) => Math.round(valueAt(p90, minute) + unrest(minute))),
    failed: minutes.map((minute) => valueAt(failed, minute)),
  };
}

const SLA: Slas = {
  default: { average: 1_000, percentiles: { 90: 2_000 }, error_rate: 10_000 },
  overrides: { Export: { average: 5_000, percentiles: { 90: 10_000 }, error_rate: null } },
};

/** What was measured is the same in both. The first run has nothing before it. */
export function newRun(first: boolean): RunResults {
  return {
    name: first ? "Stress" : "Stress 2",
    start: new Date(2026, 8, 21, 14).getTime(),
    lasts: LASTS,
    requests: 3_214_880,
    main: "Checkout",
    points: measured(),
    phases: ["ramp_up", "steady", "ramp_down"],
    edges: [7.2 * MINUTE, 56 * MINUTE],
    actions: [
      { name: "Login", average: 310, p90: 820, failed: 0.009 },
      { name: "Search", average: 1_600, p90: 3_300, failed: 0.002 },
      { name: "Add to cart", average: 420, p90: 940, failed: 0.001 },
      { name: "Checkout", average: 560, p90: 1_200, failed: 0.002 },
      { name: "Payment", average: 480, p90: 1_000, failed: 0.003 },
      { name: "Refund", average: 1_400, p90: 2_900, failed: 0.004 },
      { name: "Export", average: 3_100, p90: 6_000, failed: 0 },
    ],
    files: [
      {
        name: "stress-2.jtl",
        size: 612 * MB,
        found: "1,607,440 requests. CSV, comma, with header.",
        also: "1 cut-off line at the end was skipped.",
      },
      {
        name: "stress-2-b.jtl",
        size: 598 * MB,
        found: "1,607,440 requests, from the second pair of injectors.",
        also: "Same start time, so both count as one run.",
      },
      {
        name: "checkout.jmx",
        size: 214 * KB,
        found: "1,500 users, 60 minutes, 4 scenarios.",
        also: "2 passwords were removed before anyone can read it.",
      },
      { name: "jmeter.log", size: 3 * MB, found: "No errors, 2 warnings." },
      {
        name: "jmeter-server-3.log",
        size: 4 * MB,
        found: "Healthy. Highest memory 1.4 GB of 4 GB.",
        also: "No time zone in the file. Lined up with the results.",
      },
      { name: "jmeter-server-1.log", size: 4 * MB, found: "Healthy." },
      { name: "pool-metrics.csv", size: 88 * KB, found: "3 series, one value every 10 s." },
      {
        name: "Screenshot 2026-09-21 at 16.42.png",
        size: 412 * KB,
        found: "Search nodes in Grafana. Goes to the loose files.",
        also: "16:42 is when it was taken, not what it shows.",
      },
      {
        name: "results-old.jtl",
        size: 71 * MB,
        also: "4.2% of its lines are broken, the first on line 88,214. Results from it would mislead.",
        wrong: "broken",
      },
      {
        name: "heap.hprof",
        size: 1_900 * MB,
        also: "Heap dumps can't be read. A screenshot of the analysis works.",
        wrong: "unknown",
      },
    ],
    compared: first
      ? null
      : {
          run: "Stress",
          differences: [
            {
              sign: "better",
              title: "View Results Tree is gone",
              why: "The listener that filled up injector 3.",
            },
            {
              sign: "changed",
              title: "Refund step added",
              why: "5% of users now ask for a refund.",
            },
            {
              sign: "careful",
              title: "Pause after search went from 2 s to 3 s",
              why: "That is about 4% less load, so small improvements may only be this.",
            },
          ],
        },
    sla: first ? null : SLA,
    guesses: [
      {
        title: "jmeter-server-3.log is two hours ahead of UTC",
        why: "The file doesn't say. Its first request matches the results to the second this way.",
        choose: "Use UTC instead",
        other: {
          title: "jmeter-server-3.log is in UTC",
          why: "The file doesn't say. Its first request matches the results only if it starts two hours late.",
          choose: "Back to two hours ahead",
        },
      },
      {
        title: "The screenshot has no time yet",
        why: "It waits with the loose files. The AI can read the clock in it, or you set it later.",
      },
    ],
  };
}
