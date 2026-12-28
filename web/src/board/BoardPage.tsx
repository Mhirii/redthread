import { useEffect, useRef, useState } from "react";

import type { CampaignBoard } from "../api/board";
import { useBoardState } from "../state/board";
import { text } from "../text/en";
import { LoadingScreen } from "../ui/LoadingScreen";
import { BoardScreen, type Shown } from "./BoardScreen";
import { Card } from "./Card";
import { type Heights, layOut } from "./layout";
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
  mark?: string;
  shown: Shown;
  onShow: (shown: Shown) => void;
};

export function BoardPage({ campaign, ...rest }: Props) {
  const [heights, setHeights] = useState<Heights | null>(null);
  const reset = useBoardState((state) => state.reset);
  useEffect(() => reset, [reset]);
  const problems = lookAt(campaign);
  if (!heights) {
    return (
      <>
        <LoadingScreen now={text.board.loading} />
        <Measuring cards={problems.flatMap(({ cards }) => cards)} onMeasured={setHeights} />
      </>
    );
  }
  const placed = layOut(problems, heights);
  return <BoardScreen campaign={campaign} problems={problems} placed={placed} {...rest} />;
}
