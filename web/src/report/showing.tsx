import type { CampaignBoard } from "../api/board";
import type { Choosable, Unsaid } from "../api/report";
import { shownWith } from "../board/detail";
import { ShownSeveral } from "../board/Shown";

/** What the dialog says, and the changes that it makes. */
export function showing(
  campaign: CampaignBoard,
  choices: readonly Choosable[],
  unsaid: readonly Unsaid[],
) {
  const { board } = campaign;
  const cards = [...new Set(choices.flatMap(({ shows }) => shows))];
  const links = shownWith(campaign, ...cards);
  const isNew = (id: string) => board.nodes[id]?.visibility.level !== "public";
  const isOutside = ({ from, to }: { from: string; to: string }) =>
    !cards.includes(from) || !cards.includes(to);
  const outside = links.filter(({ link, known }) => {
    const found = board.links[link];
    return !known && found !== undefined && isOutside(found);
  });
  const items = [
    ...cards.filter(isNew).map((id) => ({ type: "node", id }) as const),
    ...links.filter(({ known }) => !known).map(({ link }) => ({ type: "link", id: link }) as const),
  ];
  // The same sentence can stand under several tables.
  const says = unsaid.flatMap(({ text, needs }) =>
    needs.every((id) => cards.includes(id)) ? [text] : [],
  );
  return {
    ops: items.map((item) => ({ type: "publish", item }) as const),
    details: (
      <ShownSeveral
        campaign={campaign}
        says={[...new Set(says)]}
        cards={cards.filter(isNew)}
        links={outside}
      />
    ),
  };
}

/** What goes with a card when it is hidden again: the way to it, unless another one needs it. */
export function hiding(choices: readonly Choosable[], { card, shows }: Choosable) {
  const needed = new Set(
    choices.filter((one) => one.shown && one.card !== card).flatMap((one) => one.shows),
  );
  return shows
    .filter((id) => id === card || !needed.has(id))
    .map((id) => ({ type: "set_level", item: { type: "node", id }, level: "internal" }) as const);
}
