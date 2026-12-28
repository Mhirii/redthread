import type { CheckedDependency } from "../src/generated/script/CheckedDependency";
import type { ScriptResults } from "../src/generated/script/ScriptResults";
import { ScriptContext } from "../src/ui/ScriptContext";
import { ScriptFindings } from "../src/ui/ScriptFindings";
import { ScriptTree } from "../src/ui/ScriptTree";
import { StepDetails } from "../src/ui/StepDetails";
import { useSteps } from "../src/ui/useSteps";
import { files } from "./run";

/** `level kind name` for each step. */
const steps = (
  [
    [0, "thread_group", "Buyers", true, 0, 0],
    [1, { transaction: { parent_sample: false } }, "Log in", true, 1_204, 0],
    [2, "sampler", "POST /login", true, 1_204, 12],
    [1, "controller", "Only sometimes", true, 0, 0],
    [
      2,
      "sampler",
      "GET /a/very/long/address/that/does/not/fit/on/one/line/of/this/tree",
      false,
      0,
      0,
    ],
  ] as const
).map(([level, kind, name, enabled, matched, guessed], at, all) => {
  const parent = all.findLastIndex(([one], before) => before < at && one === level - 1);
  return {
    element: {
      id: String(at),
      parent: parent < 0 ? null : String(parent),
      kind,
      name,
      enabled,
      is_user_action: typeof kind === "object",
    },
    matched,
    guessed,
  };
});

/** A script as a tree. */
export function Tree() {
  const { steps: all, chosen, closed, look, toggle } = useSteps("gallery", steps);
  return <ScriptTree steps={all} chosen={chosen} closed={closed} onLook={look} onToggle={toggle} />;
}

const dependency = (id: string, more: Partial<CheckedDependency>): CheckedDependency => ({
  dependency: { id, from: "2", to: "4", variable: "token", provenance: "static" },
  counts: {
    dependency: id,
    after_failure: { runs: 40, failed: 38 },
    after_success: { runs: 1_164, failed: 0 },
  },
  check: "consistent",
  guess: false,
  said: null,
  ...more,
});

const found: ScriptResults = {
  script: "main.jmx",
  elements: steps,
  load: [
    {
      element: "0",
      stage: "main",
      on_error: "start_next_loop",
      shape: {
        threads: { value: 30, written: "${__P(threads,30)}" },
        ramp_up: { value: { secs: 120, nanos: 0 }, written: "120" },
        loops: { value: "forever", written: "-1" },
        delay: null,
        duration: { value: { secs: 1_200, nanos: 0 }, written: "1200" },
      },
    },
  ],
  assertions: [],
  variables: [{ element: "2", reads: ["user", "password"], sets: ["token"] }],
  dependencies: [
    dependency("real", {}),
    dependency("against", { check: "contradicted" }),
    dependency("guess", { check: "not_tested", guess: true }),
    dependency("said", { said: true }),
    dependency("refused", { said: false }),
  ],
  without_source: [{ element: "4", variable: "region" }],
  unfollowed: 3,
  skipped: [{ element: "4", because_of: "2", times: 12 }],
  unmatched: [
    { label: "Old name", reason: "unknown_name", rows: 1_200 },
    { label: "", reason: "unknown_group", rows: 1 },
  ],
  unlisted: 4,
  guesses: [
    { label: "POST /login", element: "2", rows: 10 },
    { label: "POST /login", element: "4", rows: 2 },
  ],
  chosen: [{ label: "Sign in", element: "2" }],
  hidden: ["4"],
  without_thread: 7,
  gaps: [{ element: "2", content_hash: "a", excerpt: "vars.put(name + 1, token)" }],
  problems: [{ element: "3", file: "login.jmx", kind: "missing_file" }],
};

/** Everything a page can say about a script and its results, and one step of it. */
export function WhatWasRead() {
  const { steps: all, jump } = useSteps("gallery read", steps);
  const step = all.byId.get("2");
  return (
    <ScriptContext value={{ run: "run", steps: all, isChanging: false, jump }}>
      <ScriptFindings files={files} found={found} />
      <ScriptFindings files={[]} found={{ ...EMPTY, elements: steps }} />
      <ScriptFindings files={[]} found={EMPTY} />
      {step ? <StepDetails step={step} steps={all} found={found} jumps={0} /> : null}
    </ScriptContext>
  );
}

const EMPTY: ScriptResults = {
  ...found,
  elements: [],
  dependencies: [],
  without_source: [],
  unfollowed: 0,
  skipped: [],
  unmatched: [],
  unlisted: 0,
  guesses: [],
  chosen: [],
  hidden: [],
  without_thread: 0,
  gaps: [],
  problems: [],
};
