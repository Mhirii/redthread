import type { Ref } from "react";

import type { Box, Point } from "./arrange";
import type { Placed } from "./layout";
import type { CardLook } from "./look";

const colours: Record<CardLook["kind"], string> = {
  symptom: "fill-symptom",
  hypothesis: "fill-hypothesis",
  root_cause: "fill-cause",
  recommendation: "fill-good",
  change: "fill-change",
  open_question: "fill-question",
  note: "fill-ink-muted",
};

function strengthOf(card: CardLook, faded: boolean) {
  if (faded) return "opacity-10";
  return card.state === "ruled_out" ? "opacity-40" : "";
}

type Props = {
  cards: Placed["cards"];
  all: Box;
  faded: ReadonlySet<string>;
  /** What is on the screen now. The board moves it while the camera moves. */
  seen: Ref<SVGRectElement>;
  onGoTo: (point: Point) => void;
};

/** The whole board, small. It is a shortcut for the mouse, so the keyboard and screen readers, which
 *  have better ones, don't meet it. */
export function BoardMap({ cards, all, faded, seen, onGoTo }: Props) {
  return (
    <button
      type="button"
      tabIndex={-1}
      aria-hidden="true"
      className="block cursor-pointer"
      onClick={(event) => {
        const drawing = event.currentTarget.querySelector("svg");
        const matrix = drawing?.getScreenCTM()?.inverse();
        if (matrix) onGoTo(new DOMPoint(event.clientX, event.clientY).matrixTransform(matrix));
      }}
    >
      <svg
        viewBox={`${all.x} ${all.y} ${all.width} ${all.height}`}
        className="block h-28 w-44 overflow-hidden"
      >
        {cards.map(({ id, box, card }) => (
          <rect
            key={id}
            {...box}
            className={`${colours[card.kind]} ${strengthOf(card, faded.has(id))}`}
          />
        ))}
        <rect
          ref={seen}
          fill="none"
          strokeWidth="1.5"
          vectorEffect="non-scaling-stroke"
          className="stroke-ink"
        />
      </svg>
    </button>
  );
}
