import { useState } from "react";

import type { ElementRows } from "../generated/script/ElementRows";
import type { ElementId } from "../generated/script/ElementId";
import { useLooked } from "../state/script";
import { above, type Step, stepsOf } from "./steps";

/** The steps of a script, which one is looked at, and which ones are closed. */
export function useSteps(run: string, elements: readonly ElementRows[]) {
  const steps = stepsOf(elements);
  const looked = useLooked((state) => state[run]);
  const setLooked = (id: ElementId) => {
    useLooked.setState({ [run]: id });
  };
  const [closed, setClosed] = useState<ReadonlySet<ElementId>>(new Set());
  // Counts how often someone came here from a link, which also moves the focus.
  const [jumps, setJumps] = useState(0);
  // A corrected script may not have it any more.
  const chosen = steps.byId.get(looked ?? "") ?? steps.all[0] ?? null;
  return {
    steps,
    chosen,
    closed,
    jumps,
    look: (step: Step) => {
      setLooked(step.element.id);
    },
    toggle: (step: Step) => {
      const { id } = step.element;
      const next = new Set(closed);
      if (!next.delete(id)) next.add(id);
      setClosed(next);
      // Nothing that can't be seen stays chosen.
      if (next.has(id) && chosen && above(chosen).includes(step)) setLooked(id);
    },
    jump: (step: Step) => {
      const around = new Set(above(step).map(({ element }) => element.id));
      setClosed(new Set([...closed].filter((id) => !around.has(id))));
      setLooked(step.element.id);
      setJumps(jumps + 1);
    },
  };
}
