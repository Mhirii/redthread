/* What every run of the made-up campaign measured, for its report. The chart is made from the
   numbers of the table, so both say the same. */
import type { ResultRow, RunReport, Sla, View } from "../report";

type Action = {
  name: string;
  average: number;
  p90: number;
  failed: number;
  /** Where this one has a limit of its own. */
  own?: Partial<Sla>;
};

const MINUTE = 60_000;
const POINTS = 121;
const EXPORT = "Export";
const REFUND = "Refund";

export const SLA: Sla = { average: 1_000, p90: 2_000, failed: 0.01 };
const EXPORT_LIMITS = { average: 5_000, p90: 10_000 };

export const SCENARIOS = [
  {
    name: "Browse and search",
    share: 0.45,
    steps: ["Home page", "Search", "Filter results", "Product page", "Similar products"],
  },
  {
    name: "Buy",
    share: 0.35,
    steps: [
      "Home page",
      "Login",
      "Search",
      "Product page",
      "Add to cart",
      "Cart page",
      "Checkout",
      "Payment",
      "Confirmation",
    ],
  },
  {
    name: "Account and orders",
    share: 0.15,
    steps: ["Home page", "Login", "My orders", "Order details", "Change address", REFUND, "Logout"],
  },
  { name: "Export orders", share: 0.05, steps: ["Login", "Orders page", EXPORT, "Logout"] },
] as const;

/** p90 and errors of each action, run by run. */
const ACTIONS: Record<string, readonly (readonly [p90: number, failed: number])[]> = {
  Login: [
    [500, 0],
    [600, 0],
    [700, 0.001],
    [900, 0.013],
    [800, 0.002],
    [600, 0],
  ],
  Search: [
    [600, 0],
    [900, 0],
    [2_600, 0.002],
    [3_400, 0.003],
    [2_900, 0.003],
    [1_000, 0],
  ],
  "Add to cart": [
    [400, 0],
    [600, 0.001],
    [800, 0.001],
    [1_300, 0.009],
    [1_100, 0.006],
    [700, 0],
  ],
  Checkout: [
    [900, 0],
    [1_400, 0],
    [1_700, 0.001],
    [4_200, 0.048],
    [3_100, 0.024],
    [1_900, 0],
  ],
  Payment: [
    [700, 0],
    [900, 0],
    [1_100, 0.001],
    [3_100, 0.059],
    [2_200, 0.028],
    [900, 0.001],
  ],
  Export: [
    [4_000, 0],
    [9_000, 0.009],
    [30_000, 0.062],
    [30_000, 0.094],
    [30_000, 0.071],
    [9_500, 0.008],
  ],
};
/** Every other page, which never comes near a limit. */
const PAGES: Record<string, number> = {
  "Home page": 420,
  "Filter results": 550,
  "Product page": 600,
  "Similar products": 700,
  "Cart page": 450,
  Confirmation: 400,
  "My orders": 750,
  "Order details": 500,
  "Change address": 380,
  "Orders page": 750,
  Logout: 200,
};

const LOGIN_GONE = (at: string, seconds: number) =>
  `The error spike at ${at} is ${seconds} s in which nobody could log in.`;
const STEADY = "Response times stayed stable at full load.";
const CLIMBED = "Response times climbed during the ramp-up and stayed high.";
const CUT_OFF = "Large exports were stopped at 30 s for the whole test.";
const JUMPED =
  "Response times were stable until 14:31, then rose to about three times as much and never came back.";
const FAILED_LATE =
  "Errors started at 11:02, 90 s after all users were running, and lasted until the end.";
const BY_STEP = "Response times climbed with every step of users. Search passed 2 s at 10:12.";

/** The same without what only that card says. */
export const measuredOnly = (observed: string) =>
  observed.replace(
    /^The error spike at (?<at>\S+) is (?<seconds>\d+) s in which nobody could log in\.$/u,
    "Errors peaked at $<at>, for $<seconds> s.",
  );

/** The card that shows what stands out, as it is named in `checkout.json`. */
export function shownBy(observed: string): string | null {
  if (observed.startsWith("The error spike")) return "c1";
  const known: Record<string, string> = {
    [JUMPED]: "a1",
    [BY_STEP]: "b1",
    [FAILED_LATE]: "f1",
    [CUT_OFF]: "i1",
  };
  return known[observed] ?? null;
}

type Shape = "flat" | "climbs" | "jumps" | "fails late";
type Seen = {
  start: [hour: number, minute: number];
  requests: number;
  users: number;
  /** How much slower and how much less reliable the other pages are than with 50 users. */
  slow: number;
  failed: number;
  minutes?: number;
  /** How long each step of the ramp-up takes. */
  step?: number;
  /** The minute in which nobody could log in. */
  noLogin?: number;
  /** Of the whole run, and of the scenarios where something stood out. */
  shapes: Partial<Record<"all" | number, Shape>>;
  observed: Partial<Record<"all" | number, string[]>>;
};

const RUNS: readonly Seen[] = [
  {
    start: [9, 0],
    requests: 184_220,
    users: 50,
    slow: 1,
    failed: 0.0002,
    shapes: {},
    observed: { all: ["Response times stayed flat for the whole hour."] },
  },
  {
    start: [10, 0],
    requests: 1_460_900,
    users: 400,
    slow: 1.15,
    failed: 0.0003,
    shapes: {},
    observed: {},
  },
  {
    start: [10, 2],
    requests: 2_318_440,
    users: 800,
    slow: 1.5,
    failed: 0.0012,
    step: 6,
    shapes: { all: "climbs", 0: "climbs" },
    observed: { all: [BY_STEP], 0: [BY_STEP], 3: [CUT_OFF] },
  },
  {
    start: [14, 10],
    requests: 3_002_115,
    users: 1_500,
    slow: 1.9,
    failed: 0.007,
    noLogin: 34,
    shapes: { all: "jumps", 0: "climbs", 1: "jumps" },
    observed: {
      all: [JUMPED, LOGIN_GONE("14:44", 40)],
      0: [CLIMBED],
      1: [JUMPED, LOGIN_GONE("14:44", 40)],
      2: [STEADY, LOGIN_GONE("14:44", 40)],
      3: [CUT_OFF, LOGIN_GONE("14:44", 40)],
    },
  },
  {
    start: [10, 53],
    requests: 2_140_300,
    users: 1_100,
    slow: 1.7,
    failed: 0.004,
    shapes: { all: "fails late", 0: "climbs", 1: "fails late" },
    observed: { all: [FAILED_LATE], 0: [CLIMBED], 1: [FAILED_LATE], 3: [CUT_OFF] },
  },
  {
    start: [22, 0],
    requests: 11_604_220,
    users: 400,
    slow: 1.2,
    failed: 0.0003,
    minutes: 480,
    shapes: {},
    observed: { all: ["Response times stayed stable for all 8 hours."] },
  },
  {
    start: [14, 0],
    requests: 3_214_880,
    users: 1_500,
    slow: 1.4,
    failed: 0.002,
    noLogin: 41,
    shapes: { 0: "climbs" },
    observed: {
      all: [STEADY, LOGIN_GONE("14:41", 38)],
      0: [CLIMBED],
      1: [STEADY, LOGIN_GONE("14:41", 38)],
      2: [STEADY, LOGIN_GONE("14:41", 38)],
      3: ["Every export finished, in 6 s or less for nine out of ten.", LOGIN_GONE("14:41", 38)],
    },
  },
];
/** The run where a load generator was down, and when. */
const STRESS = 3;
const DOWN = { from: 40 * MINUTE, to: 52 * MINUTE };

const count = (value: number) => value.toLocaleString("en-US");
export const inSeconds = (millis: number) => `${(millis / 1000).toFixed(1)} s`;

/** The page of the last run shows the same numbers. */
const last: Action[] = [
  { name: "Login", average: 310, p90: 820, failed: 0.009 },
  { name: "Search", average: 1_600, p90: 3_300, failed: 0.002 },
  { name: "Add to cart", average: 420, p90: 940, failed: 0.001 },
  { name: "Checkout", average: 560, p90: 1_200, failed: 0.002 },
  { name: "Payment", average: 480, p90: 1_000, failed: 0.003 },
  { name: "Refund", average: 1_400, p90: 2_900, failed: 0.004 },
  { name: EXPORT, average: 3_100, p90: 6_000, failed: 0, own: EXPORT_LIMITS },
];

const LIMITS = ["p90", "average", "failed"] as const;

function actionOf(name: string, run: number): Action {
  const known = last.find((action) => action.name === name);
  if (run === RUNS.length - 1 && known) return known;
  const own = name === EXPORT ? { own: EXPORT_LIMITS } : {};
  const [p90, failed] = ACTIONS[name]?.[run] ?? [
    (PAGES[name] ?? 0) * (RUNS[run]?.slow ?? 1),
    RUNS[run]?.failed ?? 0,
  ];
  return { name, average: p90 * 0.47, p90, failed, ...own };
}

function rowOf(action: Action, requests: number): ResultRow {
  const { name, average, p90, failed } = action;
  // The script gives up on an export after 30 s.
  const most = name === EXPORT ? 30_000 : Infinity;
  const [p95, p99] = [Math.min(most, p90 * 1.24), Math.min(most, p90 * 1.83)];
  const limits = { ...SLA, ...action.own };
  const broken = LIMITS.filter((limit) => action[limit] > limits[limit]);
  return { name, sum: false, requests, failed, average, p90, p95, p99, broken };
}

/** Refunds only came with the last run. */
const stepsOf = (scenario: (typeof SCENARIOS)[number], run: number) =>
  scenario.steps.filter((name) => name !== REFUND || run === RUNS.length - 1);

export const scenariosUntil = (run: number) =>
  SCENARIOS.map((scenario) => ({
    name: scenario.name,
    share: scenario.share,
    steps: stepsOf(scenario, run).length,
  }));

function stepRows(run: number, scenario: number): ResultRow[] {
  const known = SCENARIOS[scenario];
  if (!known) return [];
  const steps = stepsOf(known, run);
  const each = Math.round(((RUNS[run]?.requests ?? 0) * known.share) / steps.length);
  return steps.map((name) => rowOf(actionOf(name, run), each));
}

/** Together, weighted by how often each was asked for. */
export function sumOf(name: string, rows: readonly ResultRow[]): ResultRow {
  const requests = rows.reduce((sum, row) => sum + row.requests, 0);
  const mean = (what: "average" | "failed") =>
    rows.reduce((sum, row) => sum + row[what] * row.requests, 0) / requests;
  const none = { p90: null, p95: null, p99: null, broken: [] };
  return { name, sum: true, requests, average: mean("average"), failed: mean("failed"), ...none };
}

const isAction = ({ name }: ResultRow) => name in ACTIONS || name === REFUND;

function rowsOf(run: number, scenario: number | null): ResultRow[] {
  if (scenario !== null) {
    const steps = stepRows(run, scenario);
    return [...steps, sumOf("All steps", steps)];
  }
  const all = SCENARIOS.flatMap((_, index) => stepRows(run, index));
  const names = last.map(({ name }) => name);
  const actions = names.flatMap((name) => {
    const same = all.filter((row) => row.name === name);
    const requests = same.reduce((sum, row) => sum + row.requests, 0);
    return requests > 0 ? [rowOf(actionOf(name, run), requests)] : [];
  });
  const rest = all.filter((row) => !isAction(row));
  return [...actions, sumOf("Other pages", rest), sumOf("Everything", all)];
}

export const overIn = (rows: readonly ResultRow[]) => rows.filter((row) => row.broken.length > 0);

/** The actions of a run that broke a limit. */
export const brokenIn = (run: number) => overIn(rowsOf(run, null));
export const actionsIn = (run: number) => rowsOf(run, null).filter(({ sum }) => !sum);
export const failedIn = (run: number) => rowsOf(run, null).at(-1)?.failed ?? 0;
export const p90In = (run: number, action: string) => actionOf(action, run).p90;

/** Something between -1 and 1 that looks like chance, and is the same each time. */
const unrest = (place: number, seed: number) =>
  0.5 * Math.sin(place * 1.7 + seed) +
  0.3 * Math.sin(place * 4.1 + seed * 2) +
  0.2 * Math.sin(place * 9.7 + seed * 3);

function shapeOf(run: number, scenario: number | null) {
  const seen = RUNS[run];
  const shape = seen?.shapes[scenario ?? "all"] ?? "flat";
  const step = seen?.step ?? 2;
  // Browsing needs no login.
  const noLogin = scenario === 0 ? undefined : seen?.noLogin;
  const seed = run * 7 + (scenario ?? 9) * 3;
  return Array.from({ length: POINTS }, (_, place) => {
    const minute = place / 2;
    const down = run === STRESS && minute >= 40 && minute <= 52;
    const rising = Math.min(1, Math.ceil(minute / step) * 0.2);
    const falling = minute > 58 ? Math.max(0, (60 - minute) / 2) : 1;
    const users = Math.min(rising, falling) * (down ? 0.75 : 1);
    const locked = noLogin !== undefined && minute >= noLogin && minute < noLogin + 1;
    const late = shape === "jumps" && minute >= 21;
    const slow = {
      flat: 1,
      climbs: 0.45 + rising * 1.1,
      jumps: late ? Math.min(3.1, 1 + (minute - 21) * 0.9) : 1,
      "fails late": minute < 9 ? 0.8 : 1.25,
    }[shape];
    const breaks = {
      flat: 0.05,
      climbs: 0.3 + rising * 0.4,
      jumps: late ? 1.7 : 0.12,
      "fails late": minute < 9.5 ? 0.03 : 1.1,
    }[shape];
    return {
      users,
      time: slow * (0.55 + 0.45 * users) * (1 + 0.12 * unrest(place, seed)),
      hits: users * (late ? 0.72 : 1) * (locked ? 0.55 : 1) * (1 + 0.06 * unrest(place, seed + 1)),
      errors: users * (locked ? 16 : breaks * (1 + 0.4 * unrest(place, seed + 2))),
    };
  });
}

/** Scaled until their averages are those of the table, without the time that is left out. */
function linesOf(
  run: number,
  scenario: number | null,
  leftOut: RunReport["leftOut"],
  sum: ResultRow,
) {
  const lasts = (RUNS[run]?.minutes ?? 60) * MINUTE;
  const at = Array.from({ length: POINTS }, (_, place) => (place / (POINTS - 1)) * lasts);
  const shape = shapeOf(run, scenario);
  const counts = shape.filter((_, place) => !isLeftOut(at[place] ?? 0, leftOut));
  const total = (value: (point: (typeof shape)[number]) => number) =>
    counts.reduce((all, point) => all + value(point), 0);
  const seconds = (lasts - (leftOut ? leftOut.to - leftOut.from : 0)) / 1000;
  const most =
    (RUNS[run]?.users ?? 0) * (scenario === null ? 1 : (SCENARIOS[scenario]?.share ?? 1));
  const scale = {
    time: (sum.average * total(({ hits }) => hits)) / total(({ time, hits }) => time * hits),
    hits: (sum.requests / seconds) * (counts.length / total(({ hits }) => hits)),
    errors:
      ((sum.requests * sum.failed) / seconds) * (counts.length / total(({ errors }) => errors)),
  };
  return {
    at,
    users: shape.map(({ users }) => Math.round(users * most)),
    time: shape.map(({ time }) => time * scale.time),
    hits: shape.map(({ hits }) => hits * scale.hits),
    errors: shape.map(({ errors }) => errors * scale.errors),
  };
}

export const isLeftOut = (at: number, leftOut: RunReport["leftOut"]) =>
  leftOut !== null && at >= leftOut.from && at <= leftOut.to;

/** What is said about the time that is left out. */
export const LEFT_OUT = {
  why: " 14:50 to 15:02 is left out, because one load generator was down.",
  that: " 14:50 to 15:02 is not part of these numbers.",
  nothing: "",
};
export type Says = keyof typeof LEFT_OUT;

function verdictOf(rows: readonly ResultRow[], what: "actions" | "steps", left: string) {
  const own = rows.filter(({ sum }) => !sum);
  const over = overIn(own);
  const limit = ({ name }: ResultRow) => (name === EXPORT ? EXPORT_LIMITS.p90 : SLA.p90);
  const farOver = (row: ResultRow) => (row.p90 ?? 0) / limit(row);
  const [worst] = over.toSorted((a, b) => farOver(b) - farOver(a));
  if (!worst) return `All ${own.length} ${what} stayed inside the limits.${left}`;
  const names = over.map(({ name }) => name).join(", ");
  const most = worst.broken.includes("p90")
    ? `${worst.name} was the furthest over on time, at ${inSeconds(worst.p90 ?? 0)} against ${limit(worst) / 1000} s.`
    : `${worst.name} failed ${(worst.failed * 100).toFixed(1)}% of the time, ${SLA.failed * 100}% is allowed.`;
  return `${over.length} of ${own.length} ${what} broke a limit: ${names}. ${most}${left}`;
}

function viewOf(
  run: number,
  scenario: number | null,
  when: string,
  { leftOut, says }: { leftOut: RunReport["leftOut"]; says: Says },
): View {
  const seen = RUNS[run];
  const rows = rowsOf(run, scenario);
  const sum = rows.at(-1) ?? sumOf("", []);
  const users = seen?.users ?? 0;
  const known = scenario === null ? undefined : SCENARIOS[scenario];
  const own = known ? Math.round(users * known.share) : users;
  const observed = seen?.observed[scenario ?? "all"] ?? [
    seen?.minutes
      ? "Response times stayed stable for all 8 hours."
      : `Response times stayed stable with all ${count(own)} users running.`,
  ];
  return {
    scenario: known?.name ?? null,
    ran: known
      ? `${known.name} ran with up to ${count(own)} of the ${count(users)} users.`
      : `The test ran ${when}, with up to ${count(users)} users.`,
    ...linesOf(run, scenario, leftOut, sum),
    observed,
    says: [],
    concludes: null,
    rows,
    table: null,
    verdict: verdictOf(rows, known ? "steps" : "actions", leftOut ? LEFT_OUT[says] : ""),
  };
}

const date = new Intl.DateTimeFormat("en-GB", { day: "numeric", month: "long" });
const clock = new Intl.DateTimeFormat("en-GB", { hour: "2-digit", minute: "2-digit" });

/** `leaveOut`: a confirmed card says that some of the stress run doesn't count. */
export function measuredIn(
  run: { id: string; name: string; day: number },
  index: number,
  leaveOut: boolean,
  says: Says,
): RunReport | null {
  const seen = RUNS[index];
  if (!seen) return null;
  const start = new Date(run.day).setHours(...seen.start, 0, 0);
  const lasts = (seen.minutes ?? 60) * MINUTE;
  const leftOut = leaveOut && index === STRESS ? DOWN : null;
  const when = `on ${date.format(start)}, from ${clock.format(start)} to ${clock.format(start + lasts)}`;
  return {
    id: run.id,
    name: run.name,
    start,
    lasts,
    load: `${count(seen.users)} users${seen.minutes ? ", 8 h" : ""}`,
    over: brokenIn(index).length,
    leftOut,
    gaps: leftOut ? [leftOut] : [],
    views: [null, ...SCENARIOS.keys()].map((scenario) =>
      viewOf(index, scenario, when, { leftOut, says }),
    ),
  };
}
