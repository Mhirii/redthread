/* Writes the report of the made-up campaign, as the server will: from fixed sentences, and only from
   what is measured or proven. */
import type { Board } from "../../generated/board/Board";
import type { Node } from "../../generated/board/Node";
import type { NodeId } from "../../generated/board/NodeId";
import { amountText } from "../../board/amounts";
import { asClientSees } from "../../report/clientSees";
import { fixesOf } from "../../report/fixesOf";
import type { CampaignBoard } from "../board";
import type {
  Choosable,
  Doubt,
  Finding,
  Fix,
  ForClient,
  Report,
  ReportApi,
  Sentence,
  Unsaid,
  Version,
  Written,
} from "../report";
import { storyCards } from "./checkout";
import { FINDINGS, HOW, LIMITS, MEMORY, NOT_DONE, SEARCH_AS_BEFORE, type Told } from "./findings";
import {
  actionsIn,
  brokenIn,
  failedIn,
  inSeconds,
  LEFT_OUT,
  measuredOnly,
  measuredIn,
  p90In,
  type Says,
  scenariosUntil,
  shownBy,
} from "./measurements";

const STRESS = 3;
const STRESS_2 = 6;
/** The symptom of each action, and of some other claims. */
const SHOWN_BY: Record<string, string> = {
  Login: "c1",
  Search: "b1",
  Checkout: "a1",
  Payment: "a2",
  Export: "i1",
};
const REFUND = "Refund p90";

const NUMBERS = ["No", "One", "Two", "Three", "Four", "Five", "Six", "Seven", "Eight", "Nine"];
const inWords = (count: number) => NUMBERS[count]?.toLowerCase() ?? String(count);
const percent = (share: number) => (share * 100).toFixed(1);
const month = new Intl.DateTimeFormat("en-GB", { month: "long" });

const kindOf = (board: Board, id: NodeId) => board.nodes[id]?.content.kind;

/** Links from this card to others, or the other way round. A private one never counts. */
function linked(board: Board, id: NodeId, kind: "causes" | "fixes", way: "from" | "to"): NodeId[] {
  const other = way === "from" ? "to" : "from";
  return Object.values(board.links).flatMap((link) =>
    link?.content.kind === kind && link[way] === id && link.visibility.level !== "private"
      ? [link[other]]
      : [],
  );
}

/** Whether a report may rest on it. */
function isProven(board: Board, id: NodeId): boolean {
  const node = board.nodes[id];
  if (!node || node.visibility.level === "private") return false;
  const { kind } = node.content;
  if (kind.type === "symptom") return true;
  if (kind.type === "hypothesis") return kind.status.type === "confirmed";
  if (kind.type === "root_cause") return kind.confirmed !== null;
  if (kind.type !== "recommendation") return false;
  return linked(board, id, "fixes", "from").some((cause) => isProven(board, cause));
}

const isFix = (board: Board, id: NodeId) => kindOf(board, id)?.type === "recommendation";

const nodesOf = (board: Board): Node[] =>
  Object.values(board.nodes).flatMap((node) => (node ? [node] : []));

/** How each card that counts for a report looked. */
const versionsOf = (board: Board) =>
  new Map(
    nodesOf(board).flatMap(({ id, content_seq }): [NodeId, number][] =>
      isProven(board, id) ? [[id, content_seq]] : [],
    ),
  );

/** A symptom with a confirmed cause, maybe through a confirmed hypothesis. */
function hasCause(board: Board, symptom: NodeId): boolean {
  const seen = new Set([symptom]);
  // A set also visits what is added on the way.
  for (const card of seen) {
    for (const cause of linked(board, card, "causes", "to")) {
      if (!isProven(board, cause)) continue;
      if (kindOf(board, cause)?.type === "root_cause") return true;
      seen.add(cause);
    }
  }
  return false;
}

/** From what was seen to its cause, over the first confirmed hypothesis. */
function chainOf(board: Board, cause: NodeId, proven: ReadonlySet<NodeId>): NodeId[] {
  const next = (card: NodeId, type: "hypothesis" | "symptom") =>
    linked(board, card, "causes", "from").find(
      (id) => proven.has(id) && kindOf(board, id)?.type === type,
    );
  const hypothesis = next(cause, "hypothesis");
  const symptom = (hypothesis && next(hypothesis, "symptom")) ?? next(cause, "symptom");
  return [symptom, hypothesis, cause].filter((id) => id !== undefined);
}

function symptomOf(board: Board, action: string): NodeId | null {
  const id = storyCards().get(SHOWN_BY[action] ?? "")?.id;
  const node = id
    ? board.nodes[id]
    : nodesOf(board).find(({ content }) => action === "Refund" && content.title === REFUND);
  return node && isProven(board, node.id) ? node.id : null;
}

/** In its own words, for a cause that the fixed sentences don't know. */
function plainly({ content }: Node): string {
  const { title, body, kind } = content;
  if (kind.type !== "symptom" || !kind.measured) return body || title;
  const { value, limit } = kind.measured;
  const allowed = limit ? `, ${amountText(limit)} allowed` : "";
  return `${title}: ${amountText(value)}${allowed}. ${body}`.trim();
}

/** What a version is made from. */
type From = {
  board: Board;
  /** What it may rest on. */
  proven: ReadonlySet<NodeId>;
  says: Says;
  version: Version;
};

function write(campaign: CampaignBoard, { board, proven, says: saysWhy, version }: From): Written {
  const { project } = campaign;
  const isForClient = version === "client";
  const isOn = (id: NodeId) => proven.has(id);
  const story = storyCards();
  const named = (names: readonly string[]) => names.map((name) => story.get(name)?.id ?? "");
  const sentences: Record<string, Sentence> = {};
  const say = (id: string, text: string, rests_on: NodeId[], measured = false) => {
    sentences[id] = { id, text, rests_on, measured, edited: false, changed: [], instead: null };
    return id;
  };
  /** Says it only while everything behind it is proven. */
  const sayIf = (id: string, text: string, names: readonly string[]) => {
    const cards = named(names);
    return cards.every((card) => isOn(card)) ? say(id, text, cards) : null;
  };

  const isRepeated = campaign.runs.length > STRESS_2;
  /** Only a person decides that. Until then, the numbers speak for themselves. */
  const hasWorked = (name: string) => {
    const kind = kindOf(board, story.get(name)?.id ?? "");
    return kind?.type === "recommendation" && kind.status === "worked";
  };
  const isOut = isProven(campaign.board, story.get("d4")?.id ?? "");
  /** The client only gets what was measured, without what a hidden card makes of it. */
  const isKept = (seen: string) => {
    const card = shownBy(seen);
    return !isForClient || !card || isOn(story.get(card)?.id ?? "");
  };
  const runs = campaign.runs.flatMap((run, index) => {
    const found = { id: run.id, name: run.name ?? "", day: Date.parse(run.created_at) };
    const measured = measuredIn(found, index, isOut, saysWhy);
    if (!measured) return [];
    const views = measured.views.map((view) =>
      Object.assign(view, {
        observed: view.observed.map((seen) => (isKept(seen) ? seen : measuredOnly(seen))),
      }),
    );
    return Object.assign(measured, { views });
  });
  const [from = 0, to = 0] = [runs[0]?.start, runs.at(-1)?.start];
  const between = `between ${new Date(from).getDate()} and ${new Date(to).getDate()} ${month.format(to)}`;

  const leadText = isRepeated
    ? "The shop now handles 1,500 users at checkout. Three problems remain: search, refunds, and a login that stops under load."
    : "The shop does not handle 1,500 users yet. Checkout, search and login all break the agreed limits.";
  const latest = isRepeated ? STRESS_2 : STRESS;
  const [over, actions] = [brokenIn(latest).length, actionsIn(latest).length];
  // It names no problem that the client doesn't know of.
  const numbersOnly = isRepeated
    ? `The shop now handles 1,500 users at checkout. ${over} of ${actions} actions still break the agreed limits.`
    : `The shop does not handle 1,500 users yet. ${over} of ${actions} actions break the agreed limits.`;
  const lead =
    sayIf("lead", leadText, ["a10", "b1", "c5"]) ??
    (isForClient ? say("lead", numbersOnly, [], true) : null) ??
    say(
      "lead",
      leadText,
      named(["a1", "b1", "c1"]).filter((id) => isOn(id)),
    );
  const tested = `We tested ${inWords(runs.length)} times ${between}.`;
  const sofar = isRepeated
    ? `${tested} At 1,500 users, checkout went from 4.2 s in the first stress test to 1.2 s in the second. The limit is 2 s.`
    : `${tested} Up to 400 users, everything stays inside the limits. From 800 users search becomes slow, and at 1,500 users checkout does too.`;
  const why = `${tested} The first stress test found a missing database index, which made checkout more than twice as slow as allowed. With the index back, checkout fell from 4.2 s to 1.2 s.`;
  const summary = [
    (isRepeated && hasWorked("a11") ? sayIf("tested", why, ["a1", "a10"]) : null) ??
      sayIf("tested", sofar, ["a1"]) ??
      (isForClient ? say("tested", sofar, [], true) : null),
    sayIf("memory", MEMORY, ["e1"]),
  ].filter((id) => id !== null);

  // The client may not know yet that there was one.
  const isFixTold =
    hasWorked("a11") &&
    (!isForClient || nodesOf(board).some(({ id }) => isFix(board, id) && isOn(id)));
  const stats = isRepeated
    ? [
        {
          value: "4.2 to 1.2 s",
          name: isFixTold
            ? "checkout p90, before and after the fix"
            : "checkout p90, before and after",
        },
        {
          value: `${percent(failedIn(STRESS))} to ${percent(failedIn(STRESS_2))}%`,
          name: "failed requests at 1,500 users",
        },
        { value: `${over} of ${actions}`, name: "actions still over a limit" },
      ]
    : [
        { value: "4.2 s", name: "checkout p90 at 1,500 users, 2 s allowed" },
        { value: `${percent(failedIn(STRESS))}%`, name: "failed requests, 1% allowed" },
        { value: `${over} of ${actions}`, name: "actions over a limit" },
      ];

  for (const [run, { views, leftOut }] of runs.entries()) {
    for (const [index, view] of views.entries()) {
      const id = `${run}.${index}`;
      view.says = view.observed.map((text, place) => {
        const name = shownBy(text);
        const cards = name ? named([name]).filter(isOn) : [];
        return say(`${id}.seen.${place}`, text, cards, true);
      });
      // It may also say why some of it is left out.
      view.concludes = say(
        `${id}.verdict`,
        view.verdict,
        leftOut ? named(["d4"]).filter(isOn) : [],
        true,
      );
    }
  }

  const causes = nodesOf(board).filter(
    ({ id, content }) => content.kind.type === "root_cause" && isOn(id),
  );
  const findings = causes.map((node): Finding => {
    const { id, content } = node;
    const chain = chainOf(board, id, proven);
    const known = FINDINGS.find(({ card }) => story.get(card)?.id === id);
    const card = known && story.get(known.card);
    // Someone gave one of them other words, so the fixed ones may be wrong by now.
    const behind = new Set([known?.card, ...(known?.says ?? []).flatMap(({ on }) => on)]);
    const isSame =
      card &&
      [...behind].every((name) => {
        const was = story.get(name ?? "");
        const now = board.nodes[was?.id ?? ""]?.content;
        // What was measured changes with each run, and the sentences know that.
        if (!was || !now || now.kind.type === "symptom") return true;
        return was.title === now.title && [was.body, NOT_DONE].includes(now.body);
      });
    const tell = ({ text, later, once, on }: Told, place: number) => {
      const isTested = isRepeated && (!once || hasWorked(once));
      return sayIf(`${id}.${place}`, isTested && later ? later : text, on);
    };
    const says =
      known && isSame
        ? known.says.map(tell)
        : chain.map((one, place) => {
            const told = board.nodes[one];
            return told ? say(`${id}.${place}`, plainly(told), [one]) : null;
          });
    const run = content.kind.type === "root_cause" ? content.kind.runs[0] : undefined;
    const files = [id, ...chain.slice(1, -1)].flatMap((owner) =>
      Object.values(board.links).flatMap((link) => {
        const file = link?.to === owner ? board.nodes[link.from] : undefined;
        const isShown =
          link?.content.kind === "supports" &&
          link.visibility.level !== "private" &&
          file?.content.kind.type === "evidence" &&
          file.visibility.level !== "private" &&
          // Nobody has read yet what the AI wrote about it.
          file.content.kind.body_by.type !== "ai" &&
          link.content.side_by.type !== "ai";
        const name = campaign.runs.find((one) => one.id === run)?.name ?? "";
        return isShown && file ? [{ card: owner, file: file.id, run: name }] : [];
      }),
    );
    return {
      card: id,
      title: known && isSame ? known.title : content.title,
      reopened: false,
      chain: chain.flatMap((one) => {
        const told = board.nodes[one]?.content;
        if (!told || told.kind.type === "evidence") return [];
        return [{ card: one, kind: told.kind.type, title: told.title || told.body }];
      }),
      says: says.filter((one) => one !== null),
      files: files.slice(0, 2),
    };
  });

  const fixes = nodesOf(board).flatMap(({ id, content }): Fix[] => {
    const { kind, title, body } = content;
    if (kind.type !== "recommendation" || !isOn(id)) return [];
    const fixed = linked(board, id, "fixes", "from").filter((cause) => isOn(cause));
    const says = body ? [say(`${id}.fix`, body, [id, ...fixed])] : [];
    return [{ card: id, title, status: kind.status, effort: kind.effort, says }];
  });

  const both = (action: string): [string, string] => [
    inSeconds(p90In(STRESS, action)),
    inSeconds(p90In(STRESS_2, action)),
  ];
  const compared = isRepeated
    ? {
        fixed: isFixTold,
        names: ["Stress", "Stress 2"] as [string, string],
        rows: [
          ["Failed requests", `${percent(failedIn(STRESS))}%`, `${percent(failedIn(STRESS_2))}%`],
          ["Checkout, p90", ...both("Checkout")],
          ["Payment, p90", ...both("Payment")],
          ["Order export, p90", ...both("Export")],
          ["Search, p90", ...both("Search")],
        ].map(([name = "", before = "", after = ""]) => ({ name, before, after })),
        says: sayIf("search", SEARCH_AS_BEFORE, ["b1"]),
      }
    : null;

  return {
    title: `${project.name} performance tests`,
    from,
    to,
    lead,
    stats,
    summary,
    how: {
      says: [say("how", HOW, [])],
      limits: [say("limits", LIMITS, [])],
      scenarios: scenariosUntil(runs.length - 1),
      tables: [],
    },
    runs,
    compared,
    findings,
    fixes,
    unexplained: brokenIn(latest).flatMap(({ name }) => {
      const card = symptomOf(board, name);
      return card && hasCause(board, card) ? [] : [name];
    }),
    sentences,
  };
}

/** What the editor has to know about the board, whether or not a report is written. */
function aboutBoard(campaign: CampaignBoard, versions: ReadonlyMap<NodeId, number>) {
  const { board, runs } = campaign;
  const count = (counts: (node: Node) => boolean) => nodesOf(board).filter(counts).length;
  const isKind = (type: string) => (node: Node) =>
    node.content.kind.type === type && versions.has(node.id);
  const hypotheses = (type: string) =>
    count(({ content: { kind } }) => kind.type === "hypothesis" && kind.status.type === type);
  const latest = runs.length > STRESS_2 ? STRESS_2 : STRESS;
  const stress = measuredIn({ id: "", name: "", day: 0 }, STRESS, false, "why");
  const times = stress?.views[0]?.time.filter((_, place) => place % 2 === 0) ?? [];
  const most = Math.max(...times.map((time) => time ?? 0));
  return {
    board: {
      causes: count(isKind("root_cause")),
      fixes: count(isKind("recommendation")),
      runs: runs.length,
    },
    withoutCause: brokenIn(latest).flatMap(({ name }) => {
      const card = symptomOf(board, name);
      return card && hasCause(board, card) ? [] : [{ name, card }];
    }),
    unconnected: fixesOf(board).unconnected,
    left: {
      ideas: hypotheses("open"),
      ruledOut: hypotheses("ruled_out"),
      questions: count(({ content: { kind } }) => kind.type === "open_question" && !kind.answer),
    },
    spokes: times.map((time) => (time ?? 0) / most),
  };
}

const byTitle = (board: Board, id: NodeId | undefined) =>
  board.nodes[id ?? ""]?.content.title ?? "";

/** The numbers with a unit, which say where a sentence comes from. */
const numbersIn = (text: string) =>
  [...text.matchAll(/\d[\d.,]*(?: million)? ?(?:%|[A-Za-z]+)/gu)]
    .map(([found]) => found.replaceAll(" ", ""))
    .filter((found) => !/^\d(?:of|to|and|or)$/u.test(found));

/** Everything that a version says, also in its tables. */
const textsOf = ({ sentences, stats, compared, runs }: Written): string[] => [
  ...Object.values(sentences).map(({ text }) => text),
  ...stats.map(({ value }) => value),
  ...(compared?.rows.flatMap(({ before, after }) => [before, after]) ?? []),
  ...runs.flatMap(({ views }) =>
    views.flatMap(({ rows }) =>
      rows.flatMap(({ average, p90, failed }) => [
        inSeconds(average),
        inSeconds(p90 ?? 0),
        `${percent(failed)}%`,
      ]),
    ),
  ),
];

/** What stays away from the client, and what the editor should look at before it goes out. */
function aboutClient(
  { board }: CampaignBoard,
  {
    full,
    client,
    whole,
    own,
    gapNamed,
  }: {
    full: { written: Written; proven: ReadonlySet<NodeId> };
    client: { written: Written; board: Board };
    /** The client version if everything were shown. */
    whole: Written;
    own: ReadonlyMap<string, Pick<Sentence, "text" | "rests_on">>;
    gapNamed: boolean;
  },
): ForClient {
  const { written, proven } = full;
  const isShown = (id: NodeId) => client.board.nodes[id] !== undefined;
  const isChecked = (id: NodeId) => Boolean(board.nodes[id]?.verified);
  const said = client.written.sentences;
  const findingOf = new Map(
    whole.findings.flatMap(({ card, says }) => says.map((id) => [id, card] as const)),
  );
  // The dialog shows a recommendation as it is on its card.
  const onCard = new Set(whole.fixes.flatMap(({ says }) => says));
  const unsaid = Object.values(whole.sentences).flatMap(({ id, text, rests_on }): Unsaid[] => {
    const mine = own.get(id);
    if (onCard.has(id) || (said[id] && (mine || said[id].text === text))) return [];
    const finding = findingOf.get(id);
    const needs = [...rests_on, ...(finding ? [finding] : [])].filter((card) => !isShown(card));
    return needs.length > 0 ? [{ text: mine?.text ?? text, needs }] : [];
  });
  const choices = [
    ...written.findings.map(({ card, title }): Choosable => {
      // What is shown stays on the list when it changes, or hiding would forget it.
      const shows = chainOf(board, card, proven).filter(
        (id) => id === card || isChecked(id) || isShown(id),
      );
      const [shown, checked] = [isShown(card), isChecked(card)];
      return { card, title, kind: "root_cause", shown, checked, shows };
    }),
    ...written.fixes.map(({ card, title }): Choosable => {
      const [shown, checked] = [isShown(card), isChecked(card)];
      return { card, title, kind: "recommendation", shown, checked, shows: [card] };
    }),
  ];
  const missing = (sentence: string) =>
    written.sentences[sentence]?.rests_on.find((card) => !isShown(card));
  const kept = new Set(Object.keys(client.written.sentences));
  /** Nothing is hidden when the other version only says it differently. */
  const without = (at: string, says: readonly string[]) =>
    says.flatMap((id) => {
      const card = kept.has(id) ? undefined : missing(id);
      return card ? [{ at, name: byTitle(board, card) }] : [];
    });
  const hidden: ForClient["hidden"] = [
    ...without("summary", written.summary),
    ...written.findings.flatMap(({ card, title, says }) =>
      isShown(card) ? without(card, says) : [{ at: "findings", name: title }],
    ),
    ...written.fixes
      .filter(({ card }) => !isShown(card))
      .map(({ title }) => ({ at: "fixes", name: title })),
  ];
  const isExplained = isShown(storyCards().get("d4")?.id ?? "");
  // Someone's own words may have taken its place.
  const isMentioned = (run: number) => {
    const id = `${run}.0.verdict`;
    return gapNamed && (own.get(id) ?? said[id])?.text.includes(LEFT_OUT.that.trim());
  };
  const gaps = client.written.runs.flatMap(({ leftOut, start, name }, run): Doubt[] =>
    leftOut && !isExplained && !isMentioned(run)
      ? [{ type: "gap", run, name, from: start + leftOut.from, to: start + leftOut.to }]
      : [],
  );
  const alone = client.written.fixes.flatMap(({ card, title }): Doubt[] =>
    linked(client.board, card, "fixes", "from").some(isShown)
      ? []
      : [{ type: "alone", card, title }],
  );
  const old = choices.flatMap(({ card, title, shown, checked }): Doubt[] =>
    shown && !checked ? [{ type: "old", card, title }] : [],
  );
  const hiddenCards = nodesOf(board).filter(
    ({ id, content }) => !isShown(id) && content.kind.type !== "evidence",
  );
  const known = new Set(numbersIn(textsOf(client.written).join("\n")));
  /** Each number that only something hidden gives, with its card. */
  const secret = new Map(
    [
      ...unsaid.map(({ text, needs }) => ({ text, card: needs[0] })),
      ...hiddenCards.map((node) => ({ text: plainly(node), card: node.id })),
    ].flatMap(({ text, card }) =>
      numbersIn(text).flatMap((one) => (known.has(one) ? [] : [[one, card] as const])),
    ),
  );
  const names = nodesOf(board)
    .flatMap(({ id, content: { title, kind } }) =>
      isShown(id) || kind.type === "evidence" || title === "" ? [] : [title],
    )
    .concat(choices.flatMap(({ shown, title }) => (shown ? [] : [title])));
  const named = Object.keys(client.written.sentences).flatMap((sentence): Doubt[] => {
    const mine = own.get(sentence);
    const text = mine?.text.toLowerCase();
    const card = mine?.rests_on.find((id) => !isShown(id));
    const title =
      names.find((name) => text?.includes(name.toLowerCase())) ??
      byTitle(
        board,
        card ?? numbersIn(mine?.text ?? "").flatMap((one) => secret.get(one) ?? [])[0],
      );
    return title ? [{ type: "named", sentence, title }] : [];
  });
  return {
    choices,
    unsaid,
    hidden,
    doubts: [...old, ...gaps, ...alone, ...named],
    gapNamed: gapNamed && !isExplained && gaps.length === 0,
  };
}

type Versions = ReadonlyMap<NodeId, number>;

/** What a person did to one version. */
const untouched = () => ({
  /** Their words, and what those rested on then. */
  own: new Map<string, Pick<Sentence, "text" | "rests_on">>(),
  /** How the cards behind a sentence looked when a person last read it. */
  read: new Map<string, Versions>(),
});

export function reportOf(load: () => Promise<CampaignBoard>): ReportApi {
  let kept: { written: Written; versions: Versions; runs: number } | null = null;
  let gapNamed = false;
  const touched = { internal: untouched(), client: untouched() };

  /** It always follows what the client may see now, but covers the same runs as the other one. */
  function writeForClient(campaign: CampaignBoard, runs: number) {
    const proven = new Set(versionsOf(campaign.board).keys());
    const board = asClientSees(campaign.board);
    const covered = { ...campaign, runs: campaign.runs.slice(0, runs) };
    const why = storyCards().get("d4")?.id ?? "";
    const isTold = proven.has(why) && board.nodes[why] !== undefined;
    const written = write(covered, {
      board,
      proven: new Set([...proven].filter((id) => board.nodes[id])),
      says: isTold ? "why" : gapNamed ? "that" : "nothing",
      version: "client",
    });
    return { board, written };
  }

  function sentencesOf({ sentences }: Written, version: Version, now: Versions, before: Versions) {
    const { own, read } = touched[version];
    const told = Object.values(sentences).map((one): [string, Sentence] => {
      const mine = own.get(one.id);
      const { text, rests_on } = mine ?? one;
      const seen = read.get(one.id) ?? before;
      const changed = rests_on.filter((card) => seen.get(card) !== now.get(card));
      return [one.id, { ...one, text, rests_on, edited: mine !== undefined, changed }];
    });
    return Object.fromEntries(told);
  }

  function look(campaign: CampaignBoard, version: Version): Report {
    const now = versionsOf(campaign.board);
    const about = aboutBoard(campaign, now);
    if (!kept) return { written: null, newRuns: [], changed: 0, client: null, ...about };
    const { written, versions, runs } = kept;
    const newRuns = campaign.runs.slice(runs).map(({ name }) => name ?? "");
    if (version === "client") {
      const client = writeForClient(campaign, runs);
      const { board } = campaign;
      const isThere = (card: NodeId) => client.board.nodes[card] !== undefined;
      const proven = new Set(now.keys());
      const covered = { ...campaign, runs: campaign.runs.slice(0, runs) };
      const full = write(covered, { board, proven, says: "why", version: "internal" });
      return {
        written: {
          ...client.written,
          sentences: Object.fromEntries(
            Object.entries(sentencesOf(client.written, version, now, now)).map(([id, one]) => {
              const [rests_on, changed] = [one.rests_on, one.changed].map((all) =>
                all.filter(isThere),
              );
              return [id, Object.assign(one, { rests_on, changed })];
            }),
          ),
        },
        newRuns,
        changed: 0,
        client: aboutClient(campaign, {
          full: { written: full, proven },
          client,
          whole: write(covered, { board, proven, says: "why", version: "client" }),
          own: touched.client.own,
          gapNamed,
        }),
        ...about,
      };
    }
    const all = new Set([...now.keys(), ...versions.keys()]);
    return {
      written: {
        ...written,
        findings: written.findings.map((one) =>
          Object.assign({}, one, { reopened: !now.has(one.card) }),
        ),
        sentences: sentencesOf(written, version, now, versions),
      },
      newRuns,
      changed: [...all].filter((card) => now.get(card) !== versions.get(card)).length,
      client: null,
      ...about,
    };
  }

  const then = async (version: Version, work: (campaign: CampaignBoard) => void) => {
    const campaign = await load();
    work(campaign);
    return look(campaign, version);
  };

  return {
    load: async (version) => then(version, () => {}),
    write: async (version) =>
      then(version, (campaign) => {
        const { board, runs } = campaign;
        const versions = versionsOf(board);
        const proven = new Set(versions.keys());
        const written = write(campaign, { board, proven, says: "why", version: "internal" });
        kept = { written, versions, runs: runs.length };
        // Whoever wrote their own words still has to look at what changed behind them.
        const { own, read } = touched.internal;
        for (const id of read.keys()) if (!own.has(id)) read.delete(id);
      }),
    edit: async (version, sentence, text) =>
      then(version, (campaign) => {
        const { own, read } = touched[version];
        const written =
          version === "client" && kept
            ? writeForClient(campaign, kept.runs).written
            : kept?.written;
        if (text === null || text === written?.sentences[sentence]?.text) {
          own.delete(sentence);
          read.delete(sentence);
          return;
        }
        const { rests_on } = own.get(sentence) ?? written?.sentences[sentence] ?? { rests_on: [] };
        own.set(sentence, { text, rests_on });
        read.set(sentence, versionsOf(campaign.board));
      }),
    keep: async (version, sentence) =>
      then(version, ({ board }) => {
        touched[version].read.set(sentence, versionsOf(board));
      }),
    nameGap: async (named) =>
      then("client", () => {
        gapNamed = named;
        // Someone's own words don't follow by themselves.
        for (const [run, { leftOut }] of (kept?.written.runs ?? []).entries()) {
          const id = `${run}.0.verdict`;
          const mine = touched.client.own.get(id);
          if (!leftOut || !mine) continue;
          const text = mine.text.replace(LEFT_OUT.that, "");
          touched.client.own.set(id, { ...mine, text: named ? text + LEFT_OUT.that : text });
        }
      }),
  };
}
