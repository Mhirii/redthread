/* What each card and problem shows, worked out from the board. The components only draw it. */
import type { CampaignBoard } from "../api/board";
import type { Actor } from "../generated/board/Actor";
import type { Board } from "../generated/board/Board";
import type { NodeContent } from "../generated/board/NodeContent";
import type { Place } from "../generated/board/Place";
import type { RunId } from "../generated/board/RunId";
import type { Timestamp } from "../generated/board/Timestamp";
import { fill, LOCALE, text } from "../text/en";
import { againstLimit, amountNumber, amountText } from "./amounts";
import type { Kind } from "./links";

const words = text.board;

export type CardKind = Exclude<Kind, "evidence">;
/** Of the ones that change how a card is drawn. */
export type CardState = "suggested" | "confirmed" | "ruled_out" | "settled" | "open";

export type CardLook = {
  id: string;
  kind: CardKind;
  /** Empty for most notes. */
  title: string;
  body: string;
  /** Which run, or between which runs, and when. A long name is cut, and the time never is. */
  when: { run: string; time: string | null } | null;
  isPrivate: boolean;
  state: CardState;
  /** The state in words, or the effort of a recommendation. */
  status: string | null;
  value: {
    amount: string;
    line: string;
    /** Null without a limit. */ within: boolean | null;
  } | null;
  /** The number without the failures it explains. */
  without: string | null;
  /** What it is about, as much as fits: the first name and how many more, and the phases. */
  about: { names: string; phases: string } | null;
  /** The most frequent error of what failed first. */
  error: string | null;
  /** One value per run, for the small line. */
  runsLine: { values: number[]; limit: number | null } | null;
  /** Something newer speaks against what was confirmed. */
  checkAgain: boolean;
  filesFor: number;
  filesAgainst: number;
  author: "person" | "ai";
  /** Who found it, in words. Null where the icon has to be enough. */
  foundBy: string | null;
  /** What lies under it: the first one's name, how many in words, and how many. */
  stack: { name: string; count: string; size: number } | null;
  /** It waits for this person. */
  forYou: boolean;
  /** Null when it belongs to no run. */
  runs: RunId[] | null;
  /** What a screen reader says. */
  sentence: string;
  place: Place | null;
};

export type ProblemLook = {
  id: string;
  name: string;
  /** The line under the name. */
  line: string;
  place: Place | null;
  cards: CardLook[];
};

const COLUMNS = {
  symptom: 0,
  change: 0,
  hypothesis: 1,
  root_cause: 2,
  open_question: 2,
  recommendation: 3,
  note: 3,
} as const satisfies Record<CardKind, number>;

export const columnOf = (kind: CardKind) => COLUMNS[kind];

const clock = new Intl.DateTimeFormat(LOCALE, {
  hour: "2-digit",
  minute: "2-digit",
  hourCycle: "h23",
});

export const clockText = (time: Timestamp) => clock.format(time);

type RunNames = Map<RunId, string>;

function whenOf({ kind }: NodeContent, names: RunNames): CardLook["when"] {
  if (kind.type === "symptom") {
    const { time: at } = kind;
    const time = at?.whole_test
      ? words.card.wholeTest
      : at
        ? clock.format(at.window.start)
        : words.card.noTime;
    return { run: names.get(kind.run) ?? "", time };
  }
  if (kind.type !== "change") return null;
  const between = (line: string, run: RunId) => ({
    run: fill(line, { run: names.get(run) ?? "" }),
    time: null,
  });
  if (kind.after) return between(words.card.beforeRun, kind.after);
  return kind.before ? between(words.card.afterRun, kind.before) : null;
}

export function runsOf({ kind }: NodeContent): RunId[] | null {
  switch (kind.type) {
    case "symptom":
      return [kind.run];
    case "hypothesis":
    case "root_cause":
      return kind.runs;
    case "change":
      return kind.after ? [kind.after] : null;
    default:
      return null;
  }
}

function stateOf({ kind }: NodeContent): [CardState, string | null] {
  const { states } = words;
  switch (kind.type) {
    case "hypothesis":
      if (kind.status.type === "confirmed") return ["confirmed", states.confirmed];
      if (kind.status.type === "ruled_out") return ["ruled_out", states.ruledOut];
      return ["open", states.open];
    case "root_cause":
      return kind.confirmed ? ["confirmed", states.confirmed] : ["open", states.notConfirmed];
    case "open_question":
      return kind.answer ? ["settled", states.answered] : ["open", states.needsAnswer];
    case "recommendation":
      if (kind.status === "open") return ["open", kind.effort || states.open];
      return ["settled", kind.status === "worked" ? states.worked : states.done];
    default:
      return ["open", null];
  }
}

function bodyOf({ kind, body }: NodeContent): string {
  if (kind.type === "open_question" && kind.answer) {
    return fill(words.card.answer, { answer: kind.answer.text });
  }
  if (kind.type === "hypothesis" && kind.status.type === "ruled_out") {
    return kind.status.reason || body;
  }
  return body;
}

function measuredBy({ kind }: NodeContent): Pick<CardLook, "value" | "runsLine"> {
  if (kind.type !== "symptom" || !kind.measured) return { value: null, runsLine: null };
  const { value, limit, per_run, metric } = kind.measured;
  const comparison = limit ? againstLimit(value, limit) : { line: metric, within: null };
  const values = per_run.map(([, amount]) => amountNumber(amount));
  return {
    value: { amount: amountText(value), ...comparison },
    // One point is no line.
    runsLine: values.length > 1 ? { values, limit: limit ? amountNumber(limit) : null } : null,
  };
}

/** With a code such as 200 the server was fine, and a check of the script failed. Then what that check
 *  said, when it is more than "OK". Null for a real error. */
export function checkFailed({ code, message }: { code: string; message: string }): string | null {
  if (!/^[23]\d\d$/.test(code)) return null;
  return message.trim().toUpperCase() === "OK" ? "" : message.trim();
}

function errorOf(first: { code: string; message: string } | undefined): string | null {
  if (!first?.code) return null;
  return (checkFailed(first) ?? fill(words.card.error, { code: first.code })) || null;
}

/** What an algorithm wrote about a symptom. The opened card has all of the names. */
function aboutOf({ kind }: NodeContent): Pick<CardLook, "without" | "about" | "error"> {
  if (kind.type !== "symptom") return { without: null, about: null, error: null };
  const { measured, affected = [], phases = [], codes = [] } = kind;
  const less = measured?.without_consequences;
  const [first = ""] = affected;
  const more = affected.length - 1;
  const names = more > 0 ? fill(words.card.more, { name: first, count: String(more) }) : first;
  // Three steps of a stress test are one word.
  const kinds = new Set(phases.map((phase) => words.phases[phase.kind]));
  return {
    error: errorOf(codes.find(({ is_consequence: later }) => !later)),
    without: less ? fill(words.card.without, { amount: amountText(less) }) : null,
    about: first || kinds.size > 0 ? { names, phases: [...kinds].join(", ") } : null,
  };
}

const counted = (count: number, one: string, more: string) =>
  count === 1 ? one : fill(more, { count: String(count) });

type Files = { title: string; side: "for" | "against" | null }[];

function stackOf({ kind }: NodeContent, files: Files): CardLook["stack"] {
  const failed = kind.type === "symptom" ? kind.consequences.length : 0;
  const [first] = files;
  if (!first && failed === 0) return null;
  const counts = [
    first ? counted(files.length, words.card.file, words.card.files) : null,
    failed ? counted(failed, words.card.action, words.card.actions) : null,
  ];
  return {
    name: first?.title ?? words.card.failed,
    count: counts.filter(Boolean).join(", "),
    size: files.length + failed,
  };
}

/** Whether a word stands anywhere on a card. */
export function matches(card: CardLook, search: string): boolean {
  const { title, body, value, stack, when, about, error } = card;
  const all = [
    title,
    body,
    value?.amount,
    stack?.name,
    about?.names,
    error,
    when?.run,
    when?.time,
    words.kinds[card.kind],
  ].join("\n");
  return all.toLowerCase().includes(search);
}

/** The name of a file that speaks against a card, and is newer than its confirmation. */
export function newlyAgainst(board: Board, card: string): string | null {
  const kind = board.nodes[card]?.content.kind;
  const confirmed =
    kind?.type === "root_cause"
      ? kind.confirmed
      : kind?.type === "hypothesis" && kind.status.type === "confirmed"
        ? kind.status.by
        : null;
  if (!confirmed) return null;
  const link = Object.values(board.links).find(
    (one) =>
      one?.to === card && one.content.kind === "contradicts" && one.added.seq > confirmed.seq,
  );
  return link ? (board.nodes[link.from]?.content.title ?? "") : null;
}

function filesByCard({ board }: CampaignBoard): Map<string, Files> {
  const files = new Map<string, Files>();
  for (const { from, to, content } of Object.values(board.links).filter((link) => !!link)) {
    const file = board.nodes[from];
    if (file?.content.kind.type !== "evidence") continue;
    const { kind } = content;
    const side = kind === "supports" ? "for" : kind === "contradicts" ? "against" : null;
    const known = files.get(to) ?? [];
    files.set(to, [...known, { title: file.content.title, side }]);
  }
  return files;
}

type Item = {
  id: string;
  at: number;
  content: NodeContent;
  by: Actor;
  suggested: boolean;
  isPrivate: boolean;
  place: Place | null;
};

/** The cards of each problem, with the suggestions that wait, from the oldest. */
function itemsByProblem({ board }: CampaignBoard): Map<string, Item[]> {
  const items = new Map<string, Item[]>();
  const add = (problem: string, item: Item) => {
    const known = items.get(problem);
    if (known) known.push(item);
    else items.set(problem, [item]);
  };
  for (const node of Object.values(board.nodes)) {
    if (!node?.home) continue;
    const { id, content, added, suggested_by, visibility, home } = node;
    add(home.problem, {
      id,
      content,
      at: added.at,
      by: suggested_by ?? added.by,
      place: home.place,
      suggested: false,
      isPrivate: visibility.level === "private",
    });
  }
  for (const proposal of Object.values(board.proposals)) {
    if (proposal?.status !== "pending") continue;
    for (const op of proposal.ops) {
      if (op.type !== "add_node" || !op.home) continue;
      const { id, content, home, level } = op;
      add(home.problem, {
        id,
        content,
        at: proposal.at,
        by: proposal.actor,
        place: home.place,
        suggested: true,
        isPrivate: level === "private",
      });
    }
  }
  for (const [problem, unsorted] of items) {
    items.set(
      problem,
      unsorted.toSorted((a, b) => a.at - b.at || (a.id < b.id ? -1 : 1)),
    );
  }
  return items;
}

/** Rules suggest too, without an AI. */
export const suggestedBy = ({ type }: Actor): string =>
  type === "algorithm" ? words.states.suggestedByRedthread : words.states.suggested;

/** One sentence: "Hypothesis: Connection pool exhausted. Confirmed. 8 files." */
function sentenceOf(look: Omit<CardLook, "sentence">): string {
  const { kind, title, body, value, status, stack, isPrivate, when } = look;
  const { without, error, about, foundBy } = look;
  const name = [value?.amount, title || body].filter(Boolean).join(" ");
  const at = when && [when.run, when.time].filter(Boolean).join(", ");
  const parts = [
    `${words.kinds[kind]}: ${name}`,
    at,
    without,
    error,
    about?.names,
    about?.phases,
    status,
  ];
  parts.push(foundBy, stack?.count);
  if (isPrivate) parts.push(words.states.private);
  return parts.flatMap((part) => (part ? [`${part.replace(/[.?!]$/, "")}.`] : [])).join(" ");
}

function lookAtCard(
  item: Item,
  files: Files,
  { board, names }: { board: Board; names: RunNames },
): CardLook | null {
  const { id, content, by, suggested, isPrivate, place } = item;
  const kind = content.kind.type;
  if (kind === "evidence") return null;
  const checkAgain = newlyAgainst(board, id) !== null;
  const [state, said] = suggested ? (["suggested", suggestedBy(by)] as const) : stateOf(content);
  const status = checkAgain ? words.states.checkAgain : said;
  const about = aboutOf(content);
  const look = {
    id,
    kind,
    title: content.title,
    body: bodyOf(content),
    when: whenOf(content, names),
    isPrivate,
    state,
    status,
    checkAgain,
    place,
    ...measuredBy(content),
    ...about,
    filesFor: files.filter(({ side }) => side === "for").length,
    filesAgainst: files.filter(({ side }) => side === "against").length,
    author: by.type === "person" ? ("person" as const) : ("ai" as const),
    foundBy:
      about.about && !suggested && by.type === "algorithm" ? words.panel.foundByRedthread : null,
    stack: stackOf(content, files),
    forYou: suggested || (kind === "open_question" && state === "open"),
    runs: runsOf(content),
  };
  return { ...look, sentence: sentenceOf(look) };
}

function problemLine(cards: readonly CardLook[]): string {
  const lines = words.problem;
  const waiting = cards.filter(({ forYou }) => forYou).length;
  const cause = cards.find(({ kind, state }) => kind === "root_cause" && state === "confirmed");
  const ideas = cards.filter(({ kind, state }) => kind === "hypothesis" && state === "open").length;
  const parts = [
    waiting ? fill(lines.forYou, { count: String(waiting) }) : null,
    cause ? fill(lines.explained, { cause: cause.title }) : null,
    !cause && ideas ? counted(ideas, lines.ideaOpen, lines.ideasOpen) : null,
    !cause && !ideas && cards.some(({ kind }) => kind === "symptom") ? lines.unexplained : null,
  ];
  return parts.filter(Boolean).join(". ") || lines.nothing;
}

export function runName(run: { name: string | null; number: number }): string {
  return run.name ?? fill(words.run, { number: String(run.number) });
}

export function lookAt(campaign: CampaignBoard): ProblemLook[] {
  const names = new Map(campaign.runs.map((run) => [run.id, runName(run)]));
  const files = filesByCard(campaign);
  const items = itemsByProblem(campaign);
  // As the server sends them, so that one that comes back after an undo takes its old place.
  const problems = Object.values(campaign.board.problems)
    .flatMap((problem) => problem ?? [])
    .toSorted((a, b) => (a.id < b.id ? -1 : 1));
  return problems.map((problem) => {
    const cards = (items.get(problem.id) ?? []).flatMap(
      (item) => lookAtCard(item, files.get(item.id) ?? [], { board: campaign.board, names }) ?? [],
    );
    const { id, name, place } = problem;
    return { id, name: name.text, place, cards, line: problemLine(cards) };
  });
}

export type Filter = { run: RunId | null; forYou: boolean; search: string };

/** The cards that fade. None of them goes away. A card without a run goes with its problem. */
export function fadedBy(problems: readonly ProblemLook[], filter: Filter): Set<string> {
  const search = filter.search.trim().toLowerCase();
  const faded = new Set<string>();
  for (const { cards } of problems) {
    const { run } = filter;
    const seen = run !== null && cards.some(({ runs }) => runs?.includes(run));
    for (const card of cards) {
      const elsewhere = run !== null && !(card.runs ? card.runs.includes(run) : seen);
      const waits = filter.forYou && !card.forYou;
      if (elsewhere || waits || (search && !matches(card, search))) faded.add(card.id);
    }
  }
  return faded;
}
