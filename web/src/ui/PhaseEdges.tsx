import { Slider } from "@base-ui/react/slider";

import { fill, text } from "../text/en";
import { moment } from "../text/when";

const words = text.results.phases;

/** An edge moves in this many steps over the whole run, and this many stay between two edges. */
const STEPS = 300;
const APART = 10;

type Props = {
  start: number;
  lasts: number;
  edges: readonly number[];
  /** Of the phases, so one more than there are edges. */
  names: readonly string[];
  onMove: (edges: readonly number[]) => void;
};

/** The edges of the phases, on top of a chart. They are dragged, or moved with the arrow keys. */
export function PhaseEdges({ start, lasts, edges, names, onMove }: Props) {
  return (
    <Slider.Root
      value={edges}
      min={0}
      max={lasts}
      step={lasts / STEPS}
      largeStep={(lasts / STEPS) * APART}
      minStepsBetweenValues={APART}
      thumbCollisionBehavior="none"
      onValueChange={(next) => {
        // Every phase keeps some time, also the first and the last one.
        const step = lasts / STEPS;
        onMove(next.map((edge) => Math.min(lasts - step, Math.max(step, edge))));
      }}
      // Only the edges take the mouse. Between them, it reads the chart.
      className="pointer-events-none absolute inset-0"
    >
      <Slider.Control className="size-full">
        <Slider.Track className="size-full">
          {edges.map((_, index) => (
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
              className="group pointer-events-auto flex h-full w-8 cursor-ew-resize touch-none items-center justify-center outline-none"
            >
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
