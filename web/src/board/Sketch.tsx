/* A red pen on a file, in tenths of a drawing. */
import { type PointerEvent, type ReactNode, useRef, useState } from "react";

import type { Stroke } from "../generated/board/Stroke";
import { DRAWING } from "../theme/sizes";

/** Closer together than that, points only take room. */
const APART = 25;

export const strokePath = (stroke: Stroke) =>
  `M${stroke.map(({ x, y }) => `${x / 10} ${y / 10}`).join("L")}`;

/** Lies over what a file shows. */
export function Strokes({ strokes }: { strokes: readonly Stroke[] }) {
  return (
    <svg
      aria-hidden="true"
      viewBox={`0 0 ${DRAWING.width} ${DRAWING.height}`}
      className="drawing strokes"
    >
      {strokes.map((stroke, index) => (
        // oxlint-disable-next-line react/no-array-index-key -- drawn in this order, and never moved
        <path key={index} d={strokePath(stroke)} className="stroke" />
      ))}
    </svg>
  );
}

type Props = {
  strokes: readonly Stroke[];
  onDraw: (stroke: Stroke) => void;
  children: ReactNode;
};

const share = (value: number) => Math.min(1, Math.max(0, value));

function at(event: PointerEvent) {
  const { left, top, width, height } = event.currentTarget.getBoundingClientRect();
  return {
    x: Math.round(share((event.clientX - left) / width) * DRAWING.width * 10),
    y: Math.round(share((event.clientY - top) / height) * DRAWING.height * 10),
  };
}

export function Sketch({ strokes, onDraw, children }: Props) {
  const [drawn, setDrawn] = useState<Stroke | null>(null);
  const pen = useRef<number | null>(null);
  return (
    <div
      className="sketch"
      onPointerDown={(event) => {
        if (event.button !== 0) return;
        pen.current = event.pointerId;
        event.currentTarget.setPointerCapture(event.pointerId);
        setDrawn([at(event)]);
      }}
      onPointerMove={(event) => {
        if (pen.current !== event.pointerId || !drawn) return;
        const [next, last] = [at(event), drawn.at(-1)];
        if (!last || Math.hypot(next.x - last.x, next.y - last.y) < APART) return;
        setDrawn([...drawn, next]);
      }}
      onPointerUp={() => {
        pen.current = null;
        if (drawn && drawn.length > 1) onDraw(drawn);
        setDrawn(null);
      }}
      onPointerCancel={() => {
        pen.current = null;
        setDrawn(null);
      }}
    >
      {children}
      <Strokes strokes={drawn ? [...strokes, drawn] : strokes} />
    </div>
  );
}
