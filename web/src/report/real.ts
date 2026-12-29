/* The report of a real campaign, from what the server has of it and the board beside it. */
import type { CampaignBoard } from "../api/board";
import type {
  Finding,
  Fix,
  Report,
  RunReport,
  Sentence,
  Version,
  View,
  Written,
} from "../api/report";
import { titleOf } from "../board/detail";
import type { Node } from "../generated/board/Node";
import type { HiddenPart } from "../generated/HiddenPart";
import type { ReportedRun } from "../generated/ReportedRun";
import type { ReportPage } from "../generated/ReportPage";
import type { ReportSection } from "../generated/ReportSection";
import { text } from "../text/en";
import { counted } from "../text/when";
import { forClient } from "./clientSees";
import { fixesOf } from "./fixesOf";

const { count: users } = text.results.phases;

/** Only a person can say what is missing in one without words, so it isn't there to read. */
const idsOf = ({ sentences }: ReportSection) =>
  sentences.flatMap(({ id, text: said }) => (said ? [id] : []));

/** From the first symptom over what explains it to the cause, as the sentences go. */
function chainOf(campaign: CampaignBoard, { sentences }: ReportSection, cause: string) {
  const cards = [...new Set([...sentences.flatMap(({ rests_on: on }) => on.slice(0, 1)), cause])];
  let hasSymptom = false;
  return cards.flatMap((card): Finding["chain"] => {
    const kind = campaign.board.nodes[card]?.content.kind.type;
    if (!kind || kind === "evidence" || (kind === "symptom" && hasSymptom)) return [];
    hasSymptom ||= kind === "symptom";
    return [{ card, kind, title: titleOf(campaign, card) }];
  });
}

/** The points of the server cover this long, in milliseconds. */
const EACH = 10_000;
const MINUTE = 60_000;

type Lines = Pick<View, "at" | "users" | "time" | "hits" | "errors">;

const inSecond = (count: number) => (count * 1000) / EACH;

function linesOf({ lines, window }: ReportedRun, scenario: string | null): Lines {
  const all = lines.find((one) => one.scenario === scenario);
  // A test with one scenario may only have that one.
  const points = (all ?? (scenario === null ? lines[0] : undefined))?.points ?? [];
  const start = window?.start ?? 0;
  return {
    at: points.map(({ at }) => Math.max(0, at - start)),
    users: points.map(({ users: running }) => running),
    time: points.map(({ average }) => average),
    hits: points.map(({ samples }) => inSecond(samples)),
    errors: points.map(({ failures }) => inSecond(failures)),
  };
}

/** The response time of each minute, next to the longest one. */
function spokesOf(runs: readonly ReportedRun[]) {
  const [worst] = runs.toSorted((a, b) => (b.over ?? 0) - (a.over ?? 0));
  if (!worst) return [];
  const { at, time } = linesOf(worst, null);
  const minutes = new Map<number, number>();
  for (const [index, value] of time.entries()) {
    const minute = Math.floor((at[index] ?? 0) / MINUTE);
    minutes.set(minute, Math.max(minutes.get(minute) ?? 0, value ?? 0));
  }
  const all = [...minutes.values()];
  const most = Math.max(...all, 1);
  return all.map((value) => value / most);
}

/** One without sentences is there too: nothing stood out in it. */
const viewOf = (
  run: ReportedRun,
  scenario: string | null,
  says: string[],
  table: View["table"],
): View => ({
  scenario,
  ran: "",
  ...linesOf(run, scenario),
  observed: [],
  says,
  concludes: null,
  rows: [],
  table,
  verdict: "",
});

function runOf(run: ReportedRun, sections: readonly ReportSection[]): RunReport {
  const { id, name, window, users: most, over, cannot_be_judged: cannotBeJudged } = run;
  const own = sections.flatMap((section): View[] => {
    const { place } = section;
    if (place.type !== "results" || place.run !== id) return [];
    return [viewOf(run, place.scenario, idsOf(section), section.tables[0] ?? null)];
  });
  return {
    id,
    name,
    start: window?.start ?? 0,
    lasts: window ? window.end - window.start : 0,
    load: most > 0 ? counted(users, most) : "",
    over,
    cannotBeJudged,
    leftOut: null,
    gaps: run.left_out.map(({ start, end }) => ({
      from: start - (window?.start ?? 0),
      to: end - (window?.start ?? 0),
    })),
    views: own.length > 0 ? own : [viewOf(run, null, [], null)],
  };
}

function writtenOf(campaign: CampaignBoard, { title, stats, sections, runs }: ReportPage): Written {
  const all = sections.flatMap(({ place, sentences }) =>
    sentences.map(({ id, text: said, rests_on, edited, instead }): [string, Sentence] => [
      id,
      {
        id,
        text: said,
        rests_on,
        edited,
        measured: place.type !== "how_we_tested",
        changed: [],
        instead,
      },
    ]),
  );
  const sentences = Object.fromEntries(all);
  const summary = sections.find(({ place }) => place.type === "summary");
  const told = summary ? idsOf(summary) : [];
  // What was found says more than how many tests there were.
  const lead = told.findLast((id) => sentences[id]?.rests_on.length) ?? told[0] ?? "";
  const how = sections.find(({ place }) => place.type === "how_we_tested");
  const reported = runs.filter(({ window }) => window).map((run) => runOf(run, sections));
  const windows = runs.flatMap(({ window }) => window ?? []);
  return {
    title,
    from: windows.length > 0 ? Math.min(...windows.map(({ start }) => start)) : null,
    to: windows.length > 0 ? Math.max(...windows.map(({ end }) => end)) : null,
    lead,
    stats,
    summary: told.filter((id) => id !== lead),
    how: {
      // What only a person can say asks for it there.
      says: how?.sentences.map(({ id }) => id) ?? [],
      limits: [],
      scenarios: [],
      tables: how?.tables ?? [],
    },
    runs: reported,
    compared: null,
    findings: sections.flatMap((section): Finding[] => {
      const { place, heading } = section;
      if (place.type !== "finding") return [];
      const chain = chainOf(campaign, section, place.cause);
      const says = idsOf(section);
      return [{ card: place.cause, title: heading, reopened: false, chain, says, files: [] }];
    }),
    fixes: sections.flatMap((section): Fix[] => {
      const { place, heading } = section;
      if (place.type !== "recommendation") return [];
      const { kind } = campaign.board.nodes[place.node]?.content ?? {};
      const status = kind?.type === "recommendation" ? kind.status : "open";
      // Its sentences already say what it takes.
      return [{ card: place.node, title: heading, status, effort: "", says: idsOf(section) }];
    }),
    unexplained: [],
    sentences,
  };
}

const isIdea = ({ content: { kind } }: Node, status: "open" | "ruled_out") =>
  kind.type === "hypothesis" && kind.status.type === status;

const partOf = ({ place, name }: HiddenPart) => ({
  at: place.type === "recommendation" ? "fixes" : "findings",
  name,
});

export function reportOf(all: CampaignBoard, page: ReportPage, version: Version): Report {
  const campaign = version === "client" ? forClient(all) : all;
  const { sections, runs, new_runs: newRuns, updates, without_cause: withoutCause } = page;
  const nodes = Object.values(campaign.board.nodes).flatMap((node) => node ?? []);
  const count = (counts: (node: Node) => boolean) => nodes.filter(counts).length;
  const { reported, unconnected } = fixesOf(campaign.board);
  return {
    written: sections.length > 0 ? writtenOf(campaign, page) : null,
    board: {
      causes: count(
        ({ content: { kind } }) => kind.type === "root_cause" && kind.confirmed !== null,
      ),
      fixes: reported,
      runs: runs.length + newRuns.length,
    },
    newRuns,
    changed: updates,
    withoutCause,
    unconnected: version === "client" ? 0 : unconnected,
    left: {
      ideas: count((node) => isIdea(node, "open")),
      ruledOut: count((node) => isIdea(node, "ruled_out")),
      questions: count(({ content: { kind } }) => kind.type === "open_question" && !kind.answer),
    },
    spokes: spokesOf(runs),
    client:
      version === "client"
        ? {
            onBoard: true,
            choices: [],
            unsaid: [],
            hidden: page.hidden.map(partOf),
            doubts: [],
            gapNamed: false,
          }
        : null,
  };
}
