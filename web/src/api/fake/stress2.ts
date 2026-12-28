/* What came in after the demo board was made: the stress run again, with the fixes in it. */
import type { Amount } from "../../generated/board/Amount";
import type { Board } from "../../generated/board/Board";
import type { Confidence } from "../../generated/board/Confidence";
import type { Op } from "../../generated/board/Op";
import type { Run } from "../../generated/Run";
import type { Fact } from "../board";
import { curveFile } from "./files";
import { NOT_DONE } from "./findings";
import { idOf } from "./ids";

export type Suggested = {
  reason: string;
  ops: Op[];
  confidence: Confidence;
  /** The cards that led to it. */
  rests_on: string[];
};

/** A run that waits for Reconcile. */
export type NewRun = {
  run: Run;
  files: string[];
  /** What the server finds without an AI. */
  measure: (board: Board) => { ops: Op[]; facts: Fact[] };
  /** What an AI makes of it. The decisions belong to Reconcile, and the ideas are like any other. */
  suggest: (board: Board) => { decisions: Suggested[]; ideas: Suggested[] };
  /** What is in the files it points at. */
  contents: Record<string, string>;
};

const time = (millis: number): Amount => ({ type: "time", millis });
const share = (ratio: number): Amount => ({ type: "share", ratio });
const rate = (thousandths: number): Amount => ({ type: "per_second", thousandths });

/** Measured again, by the name of the card in the story. */
const AGAIN: Record<string, Amount> = {
  a1: time(1200),
  a2: time(1000),
  a3: rate(604_000),
  b1: time(3300),
  b2: time(1600),
  c1: share(1_000_000),
  f1: share(4000),
  e2: share(20_000),
  e3: time(1200),
  i1: time(6000),
  g1: time(2300),
  h1: time(910),
};
const GONE = ["a1", "a2", "a3", "i1", "d1"];
const MINUTE = 60_000;
const at = (hour: number, minute: number) => new Date(2026, 8, 21, hour, minute).getTime();

type Known = {
  campaign: string;
  /** How many runs there were. */
  runs: number;
  /** The ID of a card in the story, or of a loose file. */
  idFor: (name: string) => string;
};

const link = (kind: "causes" | "supports", from: string, to: string, number: number): Op => ({
  type: "add_link",
  id: idOf(910 + number),
  from,
  to,
  level: "internal",
  content: {
    kind,
    rationale: "",
    rationale_by: { type: "open" },
    side_by: { type: "ai", agent: "assistant" },
  },
});

export function stress2({ campaign, runs, idFor }: Known): NewRun {
  const run: Run = {
    id: idOf(100 + runs),
    campaign,
    number: runs + 1,
    name: "Stress 2",
    kind: "stress",
    created_at: new Date(at(14, 0)).toISOString(),
  };
  const problem = idOf(901);
  const refunds = idOf(902);
  const scan = idOf(903);
  const cpu = idOf(904);
  const cpuFile = idOf(905);
  function measure(board: Board): ReturnType<NewRun["measure"]> {
    const findings = Object.entries(AGAIN).flatMap(([name, value]): Op[] => {
      const id = idFor(name);
      const kind = board.nodes[id]?.content.kind;
      if (kind?.type !== "symptom" || !kind.measured) return [];
      const { measured, consequences } = kind;
      const per_run = [...measured.per_run, [run.id, value] as [string, Amount]];
      return [{ type: "set_findings", id, measured: { ...measured, per_run }, consequences }];
    });
    const before = board.nodes[idFor("a1")]?.content.kind;
    const was = before?.type === "symptom" ? before.measured?.value : null;
    return {
      ops: [
        ...findings,
        { type: "add_problem", id: problem, name: "Refunds are slow", place: null },
        {
          type: "add_node",
          id: refunds,
          home: { problem, place: null },
          level: "internal",
          content: {
            title: "Refund p90",
            body: "Refunds are new in the test script, so nobody saw this before.",
            by_person: [],
            kind: {
              type: "symptom",
              run: run.id,
              time: {
                window: { start: at(14, 35), end: at(14, 35) + 5 * MINUTE },
                source: "data",
              },
              measured: {
                metric: "p90",
                value: time(2900),
                limit: time(2000),
                per_run: [[run.id, time(2900)]],
              },
              consequences: [],
            },
          },
        },
      ],
      facts: [
        { type: "run", name: "Stress 2", number: run.number },
        {
          type: "gone",
          cards: GONE.map(idFor),
          before: was ?? time(4200),
          after: time(1200),
        },
        { type: "again", card: idFor("c1"), at: at(14, 41) },
        { type: "new", card: refunds, amount: time(2900) },
      ],
    };
  }

  function suggest(board: Board): ReturnType<NewRun["suggest"]> {
    /** Nothing about a card that isn't there any more. */
    const about = (
      name: string,
      confidence: Confidence,
      reason: string,
      ops: (id: string) => Op[],
    ): Suggested[] => {
      const id = idFor(name);
      return board.nodes[id] ? [{ reason, ops: ops(id), confidence, rests_on: [id] }] : [];
    };
    const worked = (id: string, what: string, before: string, after: string): Op[] => {
      const kind = board.nodes[id]?.content.kind;
      const effort = kind?.type === "recommendation" ? kind.effort : "";
      const values = [{ what, before, after }];
      return [{ type: "set_recommendation", id, status: "worked", effort, values }];
    };
    return {
      decisions: [
        ...about(
          "a11",
          "high",
          "The index fixed the checkout\nSame 1,500 users, same script. The only change that touches checkout is the index, and the pool never went above 11 of 50.",
          (id) => worked(id, "Checkout p90", "4.2 s", "1.2 s"),
        ),
        ...about(
          "d5",
          "high",
          "All injectors stayed healthy\nWithout the listener, injector 3 used 1.4 GB and sent load for the full hour.",
          (id) => worked(id, "Injector memory", "4 GB", "1.4 GB"),
        ),
        ...about(
          "a9",
          "medium",
          "Rule out the locks\nThe lock waits are the same as before, and checkout is fast anyway. So they were not the reason.",
          (id) => [
            {
              type: "set_hypothesis",
              id,
              verdict: {
                type: "ruled_out",
                reason: "Lock waits are the same in Stress 2, and checkout is fast anyway.",
              },
            },
          ],
        ),
        ...about(
          "b3",
          "medium",
          "The same two search nodes again\nSearch is still slow, and the same two of six nodes hit 95%. That speaks for uneven shards rather than bad luck.",
          (id) => [
            {
              type: "add_node",
              id: cpu,
              home: null,
              level: "internal",
              content: {
                title: "CPU, busiest node, Stress 2",
                body: "95% from the first minute at full load, on the same node.",
                by_person: [],
                kind: {
                  type: "evidence",
                  run: run.id,
                  time: null,
                  strokes: [],
                  body_by: { type: "ai", agent: "assistant" },
                  content: {
                    type: "drawing",
                    kind: "curve",
                    source: {
                      type: "file",
                      file: cpuFile,
                      lines: [],
                      columns: [],
                      window: null,
                      highlight: [],
                    },
                  },
                },
              },
            },
            link("supports", cpu, id, 1),
          ],
        ),
        ...about(
          "i1",
          "medium",
          "The export had the same cause\nNobody touched the export, but it dropped from 30 s to 6 s once the index was back. That makes it one problem, not two.",
          (id) => [link("causes", idFor("a10"), id, 2)],
        ),
        ...about(
          "d1",
          "high",
          "Two cards about the same 12 minutes\n14:50 to 15:02 is unreliable because injector 3 was down. It is a consequence, not a second symptom.",
          (id) => [
            {
              type: "edit_node",
              id,
              title: null,
              body: "It used all of its 4 GB and stopped sending load for 12 minutes, so 14:50 to 15:02 is unreliable.",
            },
            { type: "remove_node", id: idFor("d2") },
          ],
        ),
        ...about(
          "e4",
          "medium",
          "heap-08h.png belongs here\nIt was loose. The clock in the picture says 05:52 and the process name is orders-svc, which matches this card.",
          (id) => [link("supports", idFor("heap-08h.png"), id, 3)],
        ),
        ...about(
          "c6",
          "low",
          "The login fix was never put in\nLogin failed again for 38 s, with the same memory limit as before. The recommendation is right, it just hasn't been done.",
          (id) => [
            {
              type: "edit_node",
              id,
              title: null,
              body: NOT_DONE,
            },
          ],
        ),
      ],
      ideas: [
        {
          confidence: "medium",
          rests_on: [refunds],
          reason:
            "The same pattern as the checkout problem: one query takes nearly all the time, and it reads every row.",
          ops: [
            {
              type: "add_node",
              id: scan,
              home: { problem, place: null },
              level: "internal",
              content: {
                title: "Refunds scan the whole table too",
                body: "The query filters on refunds.order_id, and no migration ever added an index for it.",
                by_person: [],
                kind: {
                  type: "hypothesis",
                  runs: [run.id],
                  status: { type: "open" },
                  would_settle: "The plan of the refund query.",
                  left_out: null,
                },
              },
            },
            link("causes", scan, refunds, 4),
          ],
        },
      ],
    };
  }

  return {
    run,
    files: [
      "stress-2.jtl",
      "stress-2-b.jtl",
      "checkout.jmx",
      "jmeter.log",
      "jmeter-server-3.log",
      "pool-metrics.csv",
      "Screenshot 2026-09-21 at 16.42.png",
      "jmeter-server-1.log",
    ],
    measure,
    suggest,
    contents: {
      [cpuFile]: curveFile(
        "CPU, busiest node",
        { shape: "jump", most: 100, limit: 80, to: 95, unit: "%" },
        at(14, 21),
      ),
    },
  };
}
