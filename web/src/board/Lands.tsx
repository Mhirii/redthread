/* The dashed place where something would land, and the lines it lines up with. */
import type { Placed } from "./layout";
import type { Held } from "./useDrag";

export function Lands({ held, placed }: { held: Held; placed: Placed }) {
  const box =
    held.type === "problem"
      ? placed.problems.find(({ problem }) => problem.id === held.id)?.box
      : held.home && placed.cards.find(({ id }) => id === held.id)?.box;
  return (
    <>
      {box ? (
        <div
          aria-hidden="true"
          className="lands"
          style={{ left: box.x, top: box.y, width: box.width, height: box.height }}
        />
      ) : null}
      <svg aria-hidden="true" className="wires wires-over">
        {held.guides.map(({ from, to }) => (
          <path
            key={`${from.x} ${from.y} ${to.x}`}
            d={`M${from.x} ${from.y}L${to.x} ${to.y}`}
            className="guide"
          />
        ))}
      </svg>
    </>
  );
}
