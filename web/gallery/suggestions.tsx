/* What the AI suggests, and what a new run changes. */
import { useState } from "react";

import type { Proposal } from "../src/generated/board/Proposal";
import type { Job, Work } from "../src/api/board";
import { checkoutStart } from "../src/api/fake/checkout";
import { AiTray } from "../src/board/AiTray";
import { Answer, AskTheAi, Suggested as Decide } from "../src/board/PanelAsks";
import { waitingOf } from "../src/board/proposals";
import { ReconcilePanel } from "../src/board/ReconcilePanel";
import { WhyNot } from "../src/board/WhyNot";
import { ReviewBar } from "../src/board/ReviewBar";
import { text } from "../src/text/en";
import { AskToShow } from "../src/ui/AskToShow";
import { BeforeAfter } from "../src/ui/BeforeAfter";
import { Button } from "../src/ui/Button";
import { Choice } from "../src/ui/Choice";
import { toast } from "../src/ui/toast";

const { campaign, next } = checkoutStart();
const waiting = waitingOf(campaign, []);
const [card = ""] = Object.keys(campaign.board.nodes);
const NOW = 1_790_000_000_000;

const jobOf = (id: string, change: Partial<Job>, kind: "ask" | "reconcile" = "ask"): Job => ({
  request: {
    id,
    kind,
    prompt: "",
    target: kind === "ask" ? { type: "node", id: card } : null,
    requested_by: campaign.me,
    status: "queued",
    at: NOW,
  },
  started: null,
  steps: ["Reading the query plan"],
  result: null,
  ...change,
});
const running: Partial<Job> = {
  started: NOW - 4000,
  steps: ["Reading the query plan", "Comparing it with the run before"],
};
const failed = jobOf("9", { result: "The log of the injector isn't there." });
const FAILED: Job = { ...failed, request: { ...failed.request, status: "failed" } };
const BASE: Work = {
  connected: true,
  listening: true,
  last_call: NOW,
  jobs: [
    jobOf("1", running),
    jobOf("2", {}),
    jobOf("8", { started: NOW - 1000, steps: [] }),
    jobOf("3", { result: "Nothing new on the board changes this." }),
    FAILED,
  ],
  at: NOW,
  seq: 1,
  news: [],
  reconciled: null,
};

const says = (message: string) => () => {
  toast({ message });
};

export function Suggested() {
  const [connected, setConnected] = useState(true);
  return (
    <div className="grid max-w-150 gap-6">
      <BeforeAfter
        before={{ name: "Add the index", line: "Not tried yet" }}
        after={{ name: "Add the index", line: "Worked. 4.2 s to 1.2 s" }}
        becomes="becomes"
      />
      <AskToShow
        words={text.board.askToShow}
        what={<p>The index on the customer of an order is missing.</p>}
        why="It explains why checkout is slow, and it is proven."
        impact="Our side will look responsible."
        ifHidden="The client may look for the reason in their own network."
      />
      <div>
        <AiTray
          campaign={campaign}
          work={{ ...BASE, connected }}
          suggestions={waiting.length}
          within={() => document.querySelector("main")}
          onOpen={says("Opened")}
          onStop={says("Stopped")}
          onReview={says("Reviewing")}
          onConnect={setConnected}
        />
      </div>
    </div>
  );
}

const idea = waiting.find(({ what }) => what === "idea");
const shows = waiting.find(({ what }) => what === "publish");
const ASKS = {
  decide: { name: "A suggestion" },
  answer: { name: "A question" },
  ai: { name: "The AI" },
};

/** What the opened card asks. */
export function Asking() {
  const [state, setState] = useState("decide");
  const [answer, setAnswer] = useState("");
  return (
    <>
      <Choice label="What is asked" options={optionsOf(ASKS)} chosen={state} onChoose={setState} />
      <div className="max-w-120">
        {state === "decide" ? (
          <>
            <Decide stale={false} onDecide={says("Decided")} />
            <Decide stale onDecide={says("Decided")} />
          </>
        ) : null}
        {state === "answer" ? <Answer key={answer} answer={answer} onSave={setAnswer} /> : null}
        {state === "ai"
          ? [null, jobOf("6", {}), jobOf("7", running)].map((job) => (
              <AskTheAi
                key={job?.request.id ?? "none"}
                job={job}
                onRecheck={says("Rechecking")}
                onAsk={says("Asking")}
                onStop={says("Stopped")}
                command="/redthread:redthread"
              />
            ))
          : null}
      </div>
    </>
  );
}

const BARS = {
  idea: { name: "An idea", asked: idea },
  stale: { name: "Out of date", asked: idea && { ...idea, stale: true } },
  publish: { name: "Show it to the client", asked: shows },
  change: {
    name: "Another change",
    asked: idea && {
      ...idea,
      what: "answer" as const,
      kind: "open_question" as const,
      change: {
        before: { name: "Which pool size?", line: "Needs an answer" },
        after: { name: "Which pool size?", line: "Answer: 50" },
      },
    },
  },
  none: { name: "About no card", asked: idea && { ...idea, card: null, kind: null } },
};
const optionsOf = (states: Record<string, { name: string }>) =>
  Object.entries(states).map(([value, { name }]) => ({ value, name }));

/** What someone may say after a no. */
export function SayingWhy() {
  const [open, setOpen] = useState(false);
  return (
    <>
      <Button
        onClick={() => {
          setOpen(true);
        }}
      >
        {text.board.review.why.say}
      </Button>
      {open ? (
        <WhyNot
          proposal="1"
          onSave={(_, message) => {
            setOpen(false);
            toast({ message });
          }}
          onClose={() => {
            setOpen(false);
          }}
        />
      ) : null}
    </>
  );
}

export function Reviewing() {
  const [state, setState] = useState("idea");
  const asked = Object.entries(BARS).find(([name]) => name === state)?.[1].asked;
  return (
    <>
      <Choice
        label="What is reviewed"
        options={optionsOf(BARS)}
        chosen={state}
        onChoose={setState}
      />
      <div className="relative h-150">
        {asked ? (
          <ReviewBar
            campaign={campaign}
            asked={asked}
            at={1}
            all={3}
            showButton={null}
            onDecide={(accepted) => {
              toast({ message: accepted ? "Accepted" : "Denied" });
            }}
            onLater={says("Later")}
            onOpen={says("Opened")}
            onStop={says("Stopped")}
          />
        ) : null}
      </div>
    </>
  );
}

/** What the next run would bring, with one of each kind. */
const decisions = (next?.suggest(campaign.board).decisions ?? []).map(
  ({ reason, ops }, index): Proposal => ({
    id: `decision-${index}`,
    campaign: campaign.runs[0]?.campaign ?? "",
    at: NOW,
    rewrites: [],
    actor: { type: "agent", name: "assistant", on_behalf_of: campaign.me },
    ops,
    reason,
    publish_case: null,
    // The last one is out of date.
    base_seq: index === 7 ? 0 : campaign.board.seq,
    status: (["accepted", "denied", "withdrawn"] as const)[index] ?? "pending",
  }),
);
const proposals = {
  ...campaign.board.proposals,
  ...Object.fromEntries(decisions.map((one) => [one.id, one])),
};
const after = { ...campaign, board: { ...campaign.board, proposals } };
const reconciled = {
  facts: [
    { type: "run" as const, name: "Stress 2", number: 7 },
    { type: "again" as const, card, at: NOW },
  ],
  proposals: decisions.map(({ id }) => id),
};
const STATES: Record<string, { name: string; work: Work }> = {
  news: {
    name: "New run",
    work: { ...BASE, jobs: [], news: [{ id: "stress-2", name: "Stress 2", number: 7 }] },
  },
  running: { name: "Running", work: { ...BASE, jobs: [jobOf("4", running, "reconcile")] } },
  waiting: {
    name: "Without an AI",
    work: {
      ...BASE,
      connected: false,
      listening: false,
      jobs: [jobOf("5", {}, "reconcile")],
      reconciled: { ...reconciled, proposals: [] },
    },
  },
  decisions: { name: "Decisions", work: { ...BASE, jobs: [], reconciled } },
  noAi: {
    name: "Only measured",
    work: { ...BASE, jobs: [], reconciled: { ...reconciled, proposals: [] } },
  },
  done: {
    name: "Nothing left",
    work: {
      ...BASE,
      jobs: [],
      reconciled: { ...reconciled, proposals: ["decision-0", "decision-1"] },
    },
  },
};

export function Reconciling() {
  const [state, setState] = useState("news");
  const [chosen, setChosen] = useState(reconciled.proposals[3] ?? null);
  const work = STATES[state]?.work;
  return (
    <>
      <Choice
        label="State of Reconcile"
        options={optionsOf(STATES)}
        chosen={state}
        onChoose={setState}
      />
      <div className="flex h-150 justify-end overflow-hidden rounded-l border border-border-control">
        {work ? (
          <ReconcilePanel
            byKey={false}
            campaign={after}
            work={work}
            chosen={chosen}
            onChoose={({ id }) => {
              setChosen(id);
            }}
            onDecide={says("Decided")}
            onRest={says("All accepted")}
            onStart={says("Started")}
            onStop={says("Stopped")}
            onTakeBack={says("Taken back")}
            onOpen={says("Opened")}
            onGoTo={says("There")}
            onClose={says("Closed")}
          />
        ) : null}
      </div>
    </>
  );
}
