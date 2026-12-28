import type { ElementId } from "../generated/script/ElementId";
import type { ElementRows } from "../generated/script/ElementRows";

/** An element of the script, with its place in it. */
export type Step = ElementRows & {
  /** From 1, in the order of the script. */
  number: number;
  /** From 1, for those at the top. */
  level: number;
  parent: Step | null;
  inside: Step[];
  /** Its place among those beside it, from 1, and how many they are. */
  place: number;
};

export type Steps = { all: Step[]; top: Step[]; byId: Map<ElementId, Step> };

/** Each element comes after its parent. */
export function stepsOf(elements: readonly ElementRows[]): Steps {
  const steps: Steps = { all: [], top: [], byId: new Map() };
  for (const one of elements) {
    const parent = steps.byId.get(one.element.parent ?? "") ?? null;
    const beside = parent ? parent.inside : steps.top;
    const step: Step = {
      ...one,
      number: steps.all.length + 1,
      level: (parent?.level ?? 0) + 1,
      parent,
      inside: [],
      place: beside.length + 1,
    };
    beside.push(step);
    steps.all.push(step);
    steps.byId.set(one.element.id, step);
  }
  return steps;
}

/** From the top down, without the step itself. */
export function above(step: Step): Step[] {
  const found: Step[] = [];
  for (let one = step.parent; one; one = one.parent) found.unshift(one);
  return found;
}

/** The ones that show while some are closed. */
export function visible(steps: Steps, closed: ReadonlySet<ElementId>): Step[] {
  const found: Step[] = [];
  let hiddenBelow = Infinity;
  for (const step of steps.all) {
    if (step.level > hiddenBelow) continue;
    hiddenBelow = closed.has(step.element.id) ? step.level : Infinity;
    found.push(step);
  }
  return found;
}

/** How far Page Up and Page Down go. */
const PAGE = 10;

/** What a key does in the tree: go to another step, or open or close this one. */
export function press(
  key: string,
  rows: readonly Step[],
  at: Step,
  closed: ReadonlySet<ElementId>,
): { go: Step } | { toggle: Step } | null {
  const index = rows.indexOf(at);
  const to = (wanted: number) => {
    const step = rows[Math.min(Math.max(wanted, 0), rows.length - 1)];
    return step ? { go: step } : null;
  };
  const isClosed = closed.has(at.element.id);
  const [first] = at.inside;
  switch (key) {
    case "ArrowDown":
      return to(index + 1);
    case "ArrowUp":
      return to(index - 1);
    case "PageDown":
      return to(index + PAGE);
    case "PageUp":
      return to(index - PAGE);
    case "Home":
      return to(0);
    case "End":
      return to(rows.length - 1);
    case "ArrowRight":
      if (!first) return null;
      return isClosed ? { toggle: at } : { go: first };
    case "ArrowLeft":
      if (first && !isClosed) return { toggle: at };
      return at.parent ? { go: at.parent } : null;
    default:
      return null;
  }
}
