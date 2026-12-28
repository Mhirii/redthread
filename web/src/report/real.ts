/* The report of a real campaign, from what the server has of it and the board beside it. */
import type { CampaignBoard } from "../api/board";
import type { Finding, Fix, Report, RunReport, Sentence, View, Written } from "../api/report";
import { titleOf } from "../board/detail";
import type { Node } from "../generated/board/Node";
import type { ReportedRun } from "../generated/ReportedRun";
import type { ReportPage } from "../generated/ReportPage";
import type { ReportSection } from "../generated/ReportSection";
import { text } from "../text/en";
import { counted } from "../text/when";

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

/** One without sentences is there too: nothing stood out in it. */
const viewOf = (scenario: string | null, says: string[]): View => ({
  scenario,
  ran: "",
  at: [],
  users: [],
  time: [],
  hits: [],
  errors: [],
  observed: [],
  says,
  concludes: null,
  rows: [],
  verdict: "",
});

function runOf(run: ReportedRun, sections: readonly ReportSection[]): RunReport {
  const { id, name, window, users: most, over } = run;
  const own = sections.flatMap((section): View[] => {
    const { place } = section;
    if (place.type !== "results" || place.run !== id) return [];
    return [viewOf(place.scenario, idsOf(section))];
  });
  return {
    id,
    name,
    start: window?.start ?? 0,
    lasts: window ? window.end - window.start : 0,
    load: most > 0 ? counted(users, most) : "",
    over,
    leftOut: null,
    views: own.length > 0 ? own : [viewOf(null, [])],
  };
}

function writtenOf(campaign: CampaignBoard, { title, sections, runs }: ReportPage): Written {
  const all = sections.flatMap(({ place, sentences }) =>
    sentences.map(({ id, text: said, rests_on, edited }): [string, Sentence] => [
      id,
      { id, text: said, rests_on, edited, measured: place.type !== "how_we_tested", changed: [] },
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
    stats: [],
    summary: told.filter((id) => id !== lead),
    how: { says: how ? idsOf(how) : [], limits: [], scenarios: [] },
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

export function reportOf(campaign: CampaignBoard, page: ReportPage): Report {
  const { sections, runs, new_runs: newRuns, updates, without_cause: withoutCause } = page;
  const nodes = Object.values(campaign.board.nodes).flatMap((node) => node ?? []);
  const count = (counts: (node: Node) => boolean) => nodes.filter(counts).length;
  return {
    written: sections.length > 0 ? writtenOf(campaign, page) : null,
    board: {
      causes: count(
        ({ content: { kind } }) => kind.type === "root_cause" && kind.confirmed !== null,
      ),
      fixes: count(({ content: { kind } }) => kind.type === "recommendation"),
      runs: runs.length + newRuns.length,
    },
    newRuns,
    changed: updates,
    withoutCause,
    left: {
      ideas: count((node) => isIdea(node, "open")),
      ruledOut: count((node) => isIdea(node, "ruled_out")),
      questions: count(({ content: { kind } }) => kind.type === "open_question" && !kind.answer),
    },
    spokes: [],
    client: null,
  };
}
