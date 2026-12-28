/* What React Flow draws. It only knows places and sizes, and the rest comes from the board. */
import type { Node, NodeProps, NodeTypes } from "@xyflow/react";
import { createContext, use, useLayoutEffect, useRef } from "react";

import { useBoardState } from "../state/board";
import type { Box } from "./arrange";
import { Card } from "./Card";
import type { Placed } from "./layout";
import type { CardLook } from "./look";
import { Problem } from "./Problem";

type CardNode = Node<
  { card: CardLook; height: number; inProblem: Box; problemHeight: number },
  "card"
>;
type ProblemNode = Node<{ name: string; line: string; box: Box }, "problem">;
export type BoardNode = CardNode | ProblemNode;

/** Kept out of the nodes, so that typing in the search field doesn't make them all anew. */
export const FadedCards = createContext<ReadonlySet<string>>(new Set());

export const cardElementId = (id: string) => `card-${id}`;

function CardSpot({ id, data }: NodeProps<CardNode>) {
  const current = useBoardState((state) => state.current === id);
  const faded = use(FadedCards).has(id);
  const { card, height, inProblem, problemHeight } = data;
  const spotElement = useRef<HTMLDivElement>(null);
  // The board points at the current card, and only while it is drawn.
  useLayoutEffect(() => {
    const board = spotElement.current?.closest('[role="application"]');
    if (!current || !board) return undefined;
    board.setAttribute("aria-activedescendant", cardElementId(id));
    return () => {
      board.removeAttribute("aria-activedescendant");
    };
  }, [current, id]);
  const spot = { "--x": inProblem.x, "--y": inProblem.y, "--height": problemHeight };
  return (
    <div ref={spotElement} data-card={id} className="card-spot" style={spot}>
      <Card card={card} height={height} current={current} faded={faded} id={cardElementId(id)} />
    </div>
  );
}

function ProblemSpot({ data: { name, line, box } }: NodeProps<ProblemNode>) {
  const size = { "--width": box.width, "--height": box.height, height: box.height };
  return (
    <div style={size}>
      <Problem name={name} line={line} />
    </div>
  );
}

export const nodeTypes: NodeTypes = { card: CardSpot, problem: ProblemSpot };

/** Sizes are known, so React Flow has nothing to measure. */
const sized = ({ width, height }: Box) => ({
  width,
  height,
  measured: { width, height },
  handles: [],
});

export function nodesOf({ problems, cards }: Placed): BoardNode[] {
  return [
    ...problems.map(({ problem, box }): BoardNode => ({
      id: problem.id,
      type: "problem",
      position: { x: box.x, y: box.y },
      ...sized(box),
      data: { name: problem.name, line: problem.line, box },
    })),
    ...cards.map(({ id, problem, card, height, inProblem, problemHeight }): BoardNode => ({
      id,
      type: "card",
      parentId: problem,
      ...sized(inProblem),
      position: { x: inProblem.x, y: inProblem.y },
      data: { card, height, inProblem, problemHeight },
      // Far out a card stands beside its place, so only the card itself takes clicks.
      style: { pointerEvents: "none" },
    })),
  ];
}
