import { Slider } from "@base-ui/react/slider";

import { fill, text } from "../text/en";
import { moment } from "../text/when";
import { keepInside } from "./movedEdges";

const words = text.results.phases;

/** In steps, for the keys that move an edge further at once. */
const LARGE = 10;

type Props = {
  start: number;
  lasts: number;
  edges: readonly number[];
  /** Of the phases, so one more than there are edges. */
  names: readonly string[];
  /** How far an edge moves at once, in milliseconds. */
  step: number;
  /** How many steps stay between two edges. */
  apart: number;
  onMove: (edges: readonly number[]) => void;
  /** After a drag, and after each key. */
  onLetGo?: ((edges: readonly number[]) => void) | undefined;
};

/** Half of the room to an edge beside this one. The chart is 100 `cqw` wide. */
const halfway = (one: number, other: number | undefined, lasts: number) =>
  other === undefined ? "0%" : `max(0%, 50% - ${(Math.abs(other - one) / lasts) * 50}cqw)`;

/** The edges of the phases, on top of a chart. They are dragged, or moved with the arrow keys. */
export function PhaseEdges(props: Props) {
  const { start, lasts, edges, names, step, apart, onMove, onLetGo } = props;
  return (
    <Slider.Root
      value={edges}
      min={0}
      max={lasts}
      step={step}
      largeStep={step * LARGE}
      minStepsBetweenValues={apart}
      thumbCollisionBehavior="none"
      onValueChange={(next) => {
        onMove(keepInside(next, step, lasts));
      }}
      onValueCommitted={(next) => {
        onLetGo?.(keepInside(next, step, lasts));
      }}
      // Only the edges take the mouse. Between them, it reads the chart.
      className="pointer-events-none absolute inset-0"
    >
      <Slider.Control className="size-full">
        <Slider.Track className="@container size-full">
          {edges.map((edge, index) => (
            <Slider.Thumb
              // The edges never change places.
              // oxlint-disable-next-line react/no-array-index-key -- edges have no name but their place
              key={index}
              index={index}
              // Or Safari's Tab key skips it.
              tabIndex={0}
              getAriaLabel={(place) =>
                fill(words.edge, { before: names[place] ?? "", after: names[place + 1] ?? "" })
              }
              getAriaValueText={(_formatted, value) => moment(start + value)}
              className="group flex h-full w-8 touch-none items-center justify-center outline-none"
            >
              {/* Takes the mouse. Two edges close together share the room between them. */}
              <span
                className="pointer-events-auto absolute inset-y-0 cursor-ew-resize"
                style={{
                  left: halfway(edge, edges[index - 1], lasts),
                  right: halfway(edge, edges[index + 1], lasts),
                }}
              />
              <span className="absolute inset-y-0 w-0.5 bg-ink" />
              <span className="relative flex h-7.5 w-3.5 items-center justify-center gap-0.5 rounded-s bg-ink group-has-focus-visible:outline-3 group-has-focus-visible:outline-offset-2 group-has-focus-visible:outline-focus">
                <span className="h-3 w-px bg-surface-panel" />
                <span className="h-3 w-px bg-surface-panel" />
              </span>
            </Slider.Thumb>
          ))}
        </Slider.Track>
      </Slider.Control>
    </Slider.Root>
  );
}
