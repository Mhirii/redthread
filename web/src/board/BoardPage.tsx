import { type ReactNode, useEffect, useEffectEvent, useRef, useState } from "react";
import { useStore } from "zustand";

import type { CampaignBoard } from "../api/board";
import { useBackend } from "./backend";
import { useBoardState } from "../state/board";
import { type Theme, themeStore } from "../state/theme";
import { text } from "../text/en";
import { LoadingScreen } from "../ui/LoadingScreen";
import { BoardScreen, type Shown } from "./BoardScreen";
import { Card } from "./Card";
import type { Heights } from "./layout";
import { type CardLook, lookAt } from "./look";

/** Only the browser knows how tall a card is, so all of them are drawn once, out of sight. */
function Measuring({
  cards,
  onMeasured,
}: {
  cards: readonly CardLook[];
  onMeasured: (heights: Heights) => void;
}) {
  const layer = useRef<HTMLDivElement>(null);
  useEffect(() => {
    let gone = false;
    const measure = async () => {
      // Asking for a size makes the browser fetch the typefaces of the cards.
      layer.current?.getBoundingClientRect();
      await document.fonts.ready;
      if (gone || !layer.current) return;
      const drawn = [...layer.current.children];
      const heights = drawn.map((card) => Math.ceil(card.getBoundingClientRect().height));
      onMeasured(new Map(cards.map(({ id }, index) => [id, heights[index] ?? 0])));
    };
    void measure();
    return () => {
      gone = true;
    };
  }, [cards, onMeasured]);
  return (
    <div ref={layer} aria-hidden="true" className="invisible fixed top-0 left-0">
      {cards.map((card) => (
        <Card key={card.id} card={card} />
      ))}
    </div>
  );
}

type Props = {
  campaign: CampaignBoard;
  /** What the header says. The project's name without it. */
  title?: string | undefined;
  mark?: string;
  newRun?: ReactNode;
  report?: ReactNode;
  live?: boolean;
  /** Whether the whole test of the chosen run is above the board. */
  strip?: boolean;
  /** The card that is opened first. */
  open?: string | undefined;
  shown: Shown;
  onShow: (shown: Shown) => void;
};

/** Evidence has no place of its own on the board, so it opens with the card it belongs to. */
function openOn({ board }: CampaignBoard, card: string, canLink: boolean) {
  const isFile = board.nodes[card]?.content.kind.type === "evidence";
  const on = isFile ? Object.values(board.links).find((link) => link?.from === card)?.to : card;
  // Nobody connected it yet, so the next step is to press the card it belongs to.
  if (isFile && !on && canLink) useBoardState.getState().link(card);
  if (!on || !board.nodes[on]) return;
  useBoardState.getState().open(on, { byKey: true, ...(isFile ? { file: card } : {}) });
}

/** What decides how tall a card is. */
const looksOf = ({ place: _place, runs: _runs, ...looks }: CardLook, theme: Theme) =>
  JSON.stringify({ ...looks, theme });

type Known = ReadonlyMap<string, { looks: string; height: number }>;

export function BoardPage({ campaign, open, ...rest }: Props) {
  const [known, setKnown] = useState<Known>(new Map());
  const reset = useBoardState((state) => state.reset);
  const { parts } = useBackend();
  const theme = useStore(themeStore, (state) => state.theme);
  const openFirst = useEffectEvent(() => {
    if (open) openOn(campaign, open, parts.files);
  });
  useEffect(() => {
    openFirst();
    return reset;
  }, [reset]);
  const problems = lookAt(campaign);
  const cards = problems.flatMap((problem) => problem.cards);
  // Also one whose text has changed. It keeps its old height until then.
  const unknown = cards.filter((card) => known.get(card.id)?.looks !== looksOf(card, theme));
  const measuring =
    unknown.length > 0 ? (
      <Measuring
        cards={unknown}
        onMeasured={(found) => {
          const added = unknown.map((card) => {
            const height = found.get(card.id) ?? 0;
            return [card.id, { looks: looksOf(card, theme), height }] as const;
          });
          setKnown(new Map([...known, ...added]));
        }}
      />
    ) : null;
  // Its first card is measured like any later one, without taking the page away.
  const [wasEmpty] = useState(cards.length === 0);
  if (!wasEmpty && known.size === 0 && cards.length > 0) {
    return (
      <>
        <LoadingScreen now={text.board.loading} />
        {measuring}
      </>
    );
  }
  const heights: Heights = new Map([...known].map(([id, { height }]) => [id, height]));
  return (
    <>
      <BoardScreen campaign={campaign} problems={problems} heights={heights} {...rest} />
      {measuring}
    </>
  );
}
