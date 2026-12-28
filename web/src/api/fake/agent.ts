/* An AI that works through requests, one step at a time. It never decides anything. */
import type { AgentRequest } from "../../generated/board/AgentRequest";
import type { Job, Question } from "../board";

export type Step = {
  says: string;
  /** The server can do it alone. */
  alone?: boolean;
  /** What is there once it is done. */
  onDone?: () => void;
};
export type Plan = {
  steps: Step[];
  /** Says what it found. */
  end: () => string;
};

/** How long one step takes. */
const PACE = 1200;

type Held = {
  request: AgentRequest;
  plan: Plan;
  at: number;
  started: number | null;
  result: string | null;
  timer?: ReturnType<typeof setTimeout>;
};

export function makeAgent(me: string, newId: () => string, planFor: (question: Question) => Plan) {
  let connected = true;
  let held: Held[] = [];

  function goOn(job: Held) {
    const step = job.plan.steps[job.at];
    if (!step) {
      job.result = job.plan.end();
      job.request = { ...job.request, status: "done" };
      return;
    }
    if (!connected && !step.alone) {
      job.request = { ...job.request, status: "queued" };
      job.started = null;
      return;
    }
    job.request = { ...job.request, status: "claimed" };
    job.started ??= Date.now();
    job.timer = setTimeout(() => {
      step.onDone?.();
      job.at += 1;
      goOn(job);
    }, PACE);
  }

  return {
    connected: () => connected,
    jobs: (): Job[] =>
      held.map(({ request, plan, at, started, result }) => ({
        request,
        started,
        result,
        steps: plan.steps.slice(0, at + 1).map(({ says }) => says),
        all: plan.steps.length,
      })),
    ask: (question: Question) => {
      const { kind, prompt, card } = question;
      const same = held.some(
        ({ request, result }) =>
          result === null &&
          kind !== "ask" &&
          request.kind === kind &&
          (request.target?.id ?? null) === card,
      );
      if (same) return;
      const job: Held = {
        request: {
          id: newId(),
          kind,
          prompt,
          target: card === null ? null : { type: "node", id: card },
          requested_by: me,
          status: "queued",
          at: Date.now(),
        },
        plan: planFor(question),
        at: 0,
        started: null,
        result: null,
      };
      held = [job, ...held];
      goOn(job);
    },
    stop: (id: string) => {
      clearTimeout(held.find(({ request }) => request.id === id)?.timer);
      held = held.filter(({ request }) => request.id !== id);
    },
    connect: (now: boolean) => {
      connected = now;
      for (const job of held) {
        if (job.result !== null) continue;
        clearTimeout(job.timer);
        goOn(job);
      }
    },
  };
}
