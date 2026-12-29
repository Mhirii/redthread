/* What React Flow draws. It only knows places and sizes, and the rest comes from the board. */
import type { Node, NodeProps, NodeTypes } from "@xyflow/react";
import { createContext, use, useLayoutEffect, useRef } from "react";

import { useBoardState } from "../state/board";
import { text } from "../text/en";
import { LIFTED } from "../theme/sizes";
import { Icon } from "../ui/Icon";
import type { Box } from "./arrange";
import { isNarrow, labelMost } from "./camera";
import { Card, type CardTag } from "./Card";
import type { Placed } from "./layout";
import type { CardLook } from "./look";
import { Problem } from "./Problem";
import type { Held } from "./useDrag";
import { Landing, sealOf } from "./useLanding";

type CardNode = Node<{ card: CardLook; height: number; inProblem: Box; around: Box }, "card">;
type ProblemNode = Node<{ name: string; line: string; box: Box }, "problem">;
export type BoardNode = CardNode | ProblemNode;

/** Kept out of the nodes, so that typing in the search field doesn't make them all anew. */
export const FadedCards = createContext<ReadonlySet<string>>(new Set());

/** Kept out of the nodes too: what the AI reads changes every second. */
export const CardTags = createContext<ReadonlyMap<string, CardTag>>(new Map());

/** Opens the form to rename or merge one. Null on a board that can't be changed. */
export const EditProblem = createContext<((problem: string) => void) | null>(null);

export const cardElementId = (id: string) => `card-${id}`;

function CardSpot({ id, data }: NodeProps<CardNode>) {
  const current = useBoardState((state) => state.current === id);
  const faded = use(FadedCards).has(id);
  const tag = use(CardTags).get(id);
  const landing = use(Landing);
  const canLink = use(EditProblem) !== null && data.card.state !== "suggested";
  const { card, height, inProblem, around } = data;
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
  const spot = {
    "--card-height": height,
    "--x": inProblem.x,
    "--y": inProblem.y,
    "--height": around.height,
    "--label-most": labelMost(around),
  };
  return (
    <div ref={spotElement} data-card={id} className="card-spot" style={spot}>
      <Card
        card={card}
        height={height}
        current={current}
        faded={faded}
        id={cardElementId(id)}
        tag={tag}
        lands={landing.has(id)}
        sealLands={landing.has(sealOf(id))}
      />
      {canLink ? <span aria-hidden="true" className="link-dot" /> : null}
    </div>
  );
}

function ProblemSpot({ id, data: { name, line, box } }: NodeProps<ProblemNode>) {
  const edit = use(EditProblem);
  const size = {
    "--width": box.width,
    "--height": box.height,
    "--label-most": labelMost(box),
    height: box.height,
  };
  return (
    <div data-problem={id} style={size}>
      <Problem
        narrow={isNarrow(box)}
        name={name}
        line={line}
        end={
          // By keyboard it is in the opened card, because the board is one Tab stop.
          edit ? (
            <button
              type="button"
              tabIndex={-1}
              aria-hidden="true"
              title={text.board.problem.change}
              onClick={(event) => {
                event.stopPropagation();
                edit(id);
              }}
              className="problem-edit"
            >
              <Icon name="edit" />
            </button>
          ) : null
        }
      />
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

export function nodesOf({ problems, cards }: Placed, held: Held | null): BoardNode[] {
  // What follows the mouse starts from where it stood, and lies over everything else.
  const follows = held?.dropped === null ? held : null;
  const nodes = [
    ...problems.map(({ problem, box }): BoardNode => ({
      id: problem.id,
      type: "problem",
      position: { x: box.x, y: box.y },
      ...sized(box),
      data: { name: problem.name, line: problem.line, box },
    })),
    ...cards.map(({ id, problem, card, height, inProblem, around }): BoardNode => ({
      id,
      type: "card",
      parentId: problem,
      ...sized(inProblem),
      position: { x: inProblem.x, y: inProblem.y },
      data: { card, height, inProblem, around },
      // Far out a card stands beside its place, so only the card itself takes clicks.
      style: { pointerEvents: "none" },
    })),
  ];
  if (!held) return nodes;
  // It is let go where it stands, so it doesn't glide there from where it was.
  for (const node of nodes) {
    if (node.id === held.id || node.parentId === held.id) node.className = "held";
  }
  if (!follows) return nodes;
  return nodes.map((node) => {
    if (node.id !== follows.id) return node;
    const { x, y } = follows.from;
    const lifted = Object.assign({}, node, { position: { x, y }, zIndex: LIFTED });
    delete lifted.parentId;
    return lifted;
  });
}
