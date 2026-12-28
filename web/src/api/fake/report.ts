/* Writes the report of the made-up campaign, as the server will: from fixed sentences, and only from
   what is measured or proven. */
import type { Board } from "../../generated/board/Board";
import type { Node } from "../../generated/board/Node";
import type { NodeId } from "../../generated/board/NodeId";
import { amountText } from "../../board/amounts";
import type { CampaignBoard } from "../board";
import type { Finding, Fix, Report, ReportApi, Sentence, Written } from "../report";
import { storyCards } from "./checkout";
import { FINDINGS, HOW, LIMITS, MEMORY, NOT_DONE, SEARCH_AS_BEFORE, type Told } from "./findings";
import {
  actionsIn,
  brokenIn,
  failedIn,
  inSeconds,
  measuredIn,
  p90In,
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
function chainOf(board: Board, cause: NodeId): NodeId[] {
  const next = (card: NodeId, type: "hypothesis" | "symptom") =>
    linked(board, card, "causes", "from").find(
      (id) => isProven(board, id) && kindOf(board, id)?.type === type,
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

function write(campaign: CampaignBoard): Written {
  const { board, project } = campaign;
  const story = storyCards();
  const named = (names: readonly string[]) => names.map((name) => story.get(name)?.id ?? "");
  const sentences: Record<string, Sentence> = {};
  const say = (id: string, text: string, rests_on: NodeId[], measured = false) => {
    sentences[id] = { id, text, rests_on, measured, edited: false, changed: [] };
    return id;
  };
  /** Says it only while everything behind it is proven. */
  const sayIf = (id: string, text: string, names: readonly string[]) => {
    const cards = named(names);
    return cards.every((card) => isProven(board, card)) ? say(id, text, cards) : null;
  };

  const isRepeated = campaign.runs.length > STRESS_2;
  /** Only a person decides that. Until then, the numbers speak for themselves. */
  const hasWorked = (name: string) => {
    const kind = kindOf(board, story.get(name)?.id ?? "");
    return kind?.type === "recommendation" && kind.status === "worked";
  };
  const isOut = isProven(board, story.get("d4")?.id ?? "");
  const runs = campaign.runs.flatMap((run, index) => {
    const found = { id: run.id, name: run.name ?? "", day: Date.parse(run.created_at) };
    return measuredIn(found, index, isOut) ?? [];
  });
  const [from = 0, to = 0] = [runs[0]?.start, runs.at(-1)?.start];
  const between = `between ${new Date(from).getDate()} and ${new Date(to).getDate()} ${month.format(to)}`;

  const leadText = isRepeated
    ? "The shop now handles 1,500 users at checkout. Three problems remain: search, refunds, and a login that stops under load."
    : "The shop does not handle 1,500 users yet. Checkout, search and login all break the agreed limits.";
  const lead =
    sayIf("lead", leadText, ["a10", "b1", "c5"]) ??
    say(
      "lead",
      leadText,
      named(["a1", "b1", "c1"]).filter((id) => isProven(board, id)),
    );
  const tested = `We tested ${inWords(runs.length)} times ${between}.`;
  const sofar = isRepeated
    ? `${tested} At 1,500 users, checkout went from 4.2 s in the first stress test to 1.2 s in the second. The limit is 2 s.`
    : `${tested} Up to 400 users, everything stays inside the limits. From 800 users search becomes slow, and at 1,500 users checkout does too.`;
  const why = `${tested} The first stress test found a missing database index, which made checkout more than twice as slow as allowed. With the index back, checkout fell from 4.2 s to 1.2 s.`;
  const summary = [
    (isRepeated && hasWorked("a11") ? sayIf("tested", why, ["a1", "a10"]) : null) ??
      sayIf("tested", sofar, ["a1"]),
    sayIf("memory", MEMORY, ["e1"]),
  ].filter((id) => id !== null);

  const latest = isRepeated ? STRESS_2 : STRESS;
  const over = `${brokenIn(latest).length} of ${actionsIn(latest).length}`;
  const stats = isRepeated
    ? [
        {
          value: "4.2 to 1.2 s",
          name: `checkout p90, before and after${hasWorked("a11") ? " the fix" : ""}`,
        },
        {
          value: `${percent(failedIn(STRESS))} to ${percent(failedIn(STRESS_2))}%`,
          name: "failed requests at 1,500 users",
        },
        { value: over, name: "actions still over a limit" },
      ]
    : [
        { value: "4.2 s", name: "checkout p90 at 1,500 users, 2 s allowed" },
        { value: `${percent(failedIn(STRESS))}%`, name: "failed requests, 1% allowed" },
        { value: over, name: "actions over a limit" },
      ];

  for (const [run, { views, leftOut }] of runs.entries()) {
    for (const [index, view] of views.entries()) {
      const id = `${run}.${index}`;
      for (const [place, text] of view.observed.entries()) {
        const name = shownBy(text);
        const cards = name ? named([name]).filter((card) => isProven(board, card)) : [];
        say(`${id}.seen.${place}`, text, cards, true);
      }
      // It also says why some of it is left out.
      say(`${id}.verdict`, view.verdict, leftOut ? named(["d4"]) : [], true);
    }
  }

  const causes = nodesOf(board).filter(
    ({ id, content }) => content.kind.type === "root_cause" && isProven(board, id),
  );
  const findings = causes.map((node): Finding => {
    const { id, content } = node;
    const chain = chainOf(board, id);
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
    if (kind.type !== "recommendation" || !isProven(board, id)) return [];
    const fixed = linked(board, id, "fixes", "from").filter((cause) => isProven(board, cause));
    const says = body ? say(`${id}.fix`, body, [id, ...fixed]) : null;
    return [{ card: id, title, status: kind.status, effort: kind.effort, says }];
  });

  const both = (action: string): [string, string] => [
    inSeconds(p90In(STRESS, action)),
    inSeconds(p90In(STRESS_2, action)),
  ];
  const compared = isRepeated
    ? {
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
      says: say("how", HOW, []),
      limits: say("limits", LIMITS, []),
      scenarios: scenariosUntil(runs.length - 1),
    },
    runs,
    compared,
    findings,
    fixes,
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
  const stress = measuredIn({ id: "", name: "", day: 0 }, STRESS, false);
  const times = stress?.views[0]?.time.filter((_, place) => place % 2 === 0) ?? [];
  const most = Math.max(...times);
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
    left: {
      ideas: hypotheses("open"),
      ruledOut: hypotheses("ruled_out"),
      questions: count(({ content: { kind } }) => kind.type === "open_question" && !kind.answer),
    },
    spokes: times.map((time) => time / most),
  };
}

type Versions = ReadonlyMap<NodeId, number>;

export function reportOf(load: () => Promise<CampaignBoard>): ReportApi {
  let kept: { written: Written; versions: Versions; runs: number } | null = null;
  /** What someone wrote, and what it rested on then. */
  const own = new Map<string, Pick<Sentence, "text" | "rests_on">>();
  /** How the cards behind a sentence looked when a person last read it. */
  const read = new Map<string, Versions>();

  function look(campaign: CampaignBoard): Report {
    const now = versionsOf(campaign.board);
    const about = aboutBoard(campaign, now);
    if (!kept) return { written: null, newRuns: [], changed: 0, ...about };
    const { written, versions, runs } = kept;
    const all = new Set([...now.keys(), ...versions.keys()]);
    const seen = (sentence: string, card: NodeId) => (read.get(sentence) ?? versions).get(card);
    const sentences = Object.values(written.sentences).map((one): [string, Sentence] => {
      const mine = own.get(one.id);
      const { text, rests_on } = mine ?? one;
      const changed = rests_on.filter((card) => seen(one.id, card) !== now.get(card));
      return [one.id, { ...one, text, rests_on, edited: mine !== undefined, changed }];
    });
    return {
      written: {
        ...written,
        findings: written.findings.map((one) =>
          Object.assign({}, one, { reopened: !now.has(one.card) }),
        ),
        sentences: Object.fromEntries(sentences),
      },
      newRuns: campaign.runs.slice(runs).map(({ name }) => name ?? ""),
      changed: [...all].filter((card) => now.get(card) !== versions.get(card)).length,
      ...about,
    };
  }

  const then = async (work: (campaign: CampaignBoard) => void) => {
    const campaign = await load();
    work(campaign);
    return look(campaign);
  };

  return {
    load: async () => then(() => {}),
    write: async () =>
      then((campaign) => {
        const versions = versionsOf(campaign.board);
        kept = { written: write(campaign), versions, runs: campaign.runs.length };
        // Whoever wrote their own words still has to look at what changed behind them.
        for (const id of read.keys()) if (!own.has(id)) read.delete(id);
      }),
    edit: async (sentence, text) =>
      then(({ board }) => {
        if (text === null || text === kept?.written.sentences[sentence]?.text) {
          own.delete(sentence);
          read.delete(sentence);
          return;
        }
        const { rests_on } = own.get(sentence) ??
          kept?.written.sentences[sentence] ?? { rests_on: [] };
        own.set(sentence, { text, rests_on });
        read.set(sentence, versionsOf(board));
      }),
    keep: async (sentence) =>
      then(({ board }) => {
        read.set(sentence, versionsOf(board));
      }),
  };
}
