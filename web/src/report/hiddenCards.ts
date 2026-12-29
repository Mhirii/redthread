/* The cards that only the team sees, and what has to come along when one is shown to the client. */
import type { CampaignBoard } from "../api/board";
import { type Detail, detailOf } from "../board/detail";
import type { CardKind } from "../board/look";
import { acceptedLinks, linksOf } from "../board/threads";

export type HiddenCard = {
  id: string;
  kind: CardKind;
  name: string;
  /** What stands in the way of showing it. */
  blocked: Detail["blocked"];
  /** For a root cause: the way from what was seen to it, as far as it isn't shown yet. */
  brings: string[];
  /** On the way too, but it isn't confirmed or checked, so it can't be shown yet. */
  stays: string[];
};

/** Everything that a cause explains, along the red threads. */
function explainedBy(cause: string, next: ReadonlyMap<string, readonly string[]>): string[] {
  const reached = new Set([cause]);
  // A set also visits what is added on the way.
  for (const card of reached) for (const effect of next.get(card) ?? []) reached.add(effect);
  reached.delete(cause);
  return [...reached];
}

const ORDER: readonly CardKind[] = ["root_cause", "symptom"];
const placeOf = ({ kind }: HiddenCard) =>
  ORDER.includes(kind) ? ORDER.indexOf(kind) : ORDER.length;

function effectsOf(pairs: readonly { cause: string; effect: string }[]) {
  const next = new Map<string, string[]>();
  for (const { cause, effect } of pairs) next.set(cause, [...(next.get(cause) ?? []), effect]);
  return next;
}

/** Also over what isn't confirmed yet, but not over what was ruled out. */
function possibleEffects(campaign: CampaignBoard) {
  const isRuledOut = (id: string) => {
    const kind = campaign.board.nodes[id]?.content.kind;
    return kind?.type === "hypothesis" && kind.status.type === "ruled_out";
  };
  const causes = acceptedLinks(campaign).filter(
    ({ content, from, to }) => content.kind === "causes" && !isRuledOut(from) && !isRuledOut(to),
  );
  return effectsOf(causes.map(({ from, to }) => ({ cause: from, effect: to })));
}

/** The cards that the client knows already, and to which a red thread runs from these over cards that
 *  stay with the team. No link tells of such a thread. Mirrors `causes_for_client` in core. */
export function threadsToKnown(campaign: CampaignBoard, shown: readonly string[]): string[] {
  const { nodes } = campaign.board;
  const levelOf = (id: string) => nodes[id]?.visibility.level;
  const isSeen = (id: string) => shown.includes(id) || levelOf(id) === "public";
  const { threads } = linksOf(campaign);
  const reach = (start: string, next: ReadonlyMap<string, readonly string[]>) => {
    const found = new Set<string>();
    const passed = new Set([start]);
    // A set also visits what is added on the way.
    for (const card of passed) {
      for (const other of next.get(card) ?? []) {
        // A link right to it is told as a link, or stays internal.
        if (isSeen(other) && card !== start) found.add(other);
        if (!isSeen(other) && levelOf(other) === "internal") passed.add(other);
      }
    }
    return [...found];
  };
  const forward = effectsOf(threads);
  const back = effectsOf(threads.map(({ cause, effect }) => ({ cause: effect, effect: cause })));
  const met = shown.flatMap((id) => [...reach(id, forward), ...reach(id, back)]);
  return [...new Set(met)].filter((id) => !shown.includes(id));
}

/** Root causes first, then symptoms. A private card isn't among them. */
export function hiddenCards(campaign: CampaignBoard): HiddenCard[] {
  const next = effectsOf(linksOf(campaign).threads);
  const possible = possibleEffects(campaign);
  const cards = Object.values(campaign.board.nodes).flatMap((node): HiddenCard[] => {
    if (node?.visibility.level !== "internal") return [];
    const detail = detailOf(campaign, node.id);
    if (!detail) return [];
    const { id, kind, blocked, amount, title, body } = detail;
    const name = [amount, title || body].filter(Boolean).join(" ");
    return [{ id, kind, name, blocked, brings: [], stays: [] }];
  });
  const byId = new Map(cards.map((card) => [card.id, card]));
  const all = cards.map((card) => {
    if (card.kind !== "root_cause" || card.blocked) return card;
    return Object.assign({}, card, {
      brings: explainedBy(card.id, next).filter((id) => byId.get(id)?.blocked === null),
      stays: explainedBy(card.id, possible).filter((id) => byId.get(id)?.blocked),
    });
  });
  return all.toSorted((a, b) => placeOf(a) - placeOf(b));
}

/** For each card that comes along, the first ticked cause that needs it. */
export function comingAlong(cards: readonly HiddenCard[], ticked: ReadonlySet<string>) {
  const along = new Map<string, HiddenCard>();
  for (const card of cards) {
    if (!ticked.has(card.id)) continue;
    for (const id of card.brings) if (!along.has(id)) along.set(id, card);
  }
  return along;
}

/** Those that the client sees with these ticks. One that can't be shown is never among them. */
export function chosenOf(cards: readonly HiddenCard[], ticked: ReadonlySet<string>): string[] {
  const along = comingAlong(cards, ticked);
  return cards.flatMap(({ id, blocked }) =>
    !blocked && (ticked.has(id) || along.has(id)) ? [id] : [],
  );
}
