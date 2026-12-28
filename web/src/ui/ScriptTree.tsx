import { defaultRangeExtractor, useVirtualizer } from "@tanstack/react-virtual";
import { useEffect, useRef } from "react";

import type { ElementId } from "../generated/script/ElementId";
import { fill, text } from "../text/en";
import { amount } from "../text/size";
import { counted } from "../text/when";
import { TREE_ROW, TREE_SPARE } from "../theme/sizes";
import { Icon } from "./Icon";
import { press, type Step, type Steps, visible } from "./steps";

const words = text.parsed.tree;

const idOf = ({ element }: Step) => `step-${element.id}`;

export const kindOf = ({ element }: Step) =>
  typeof element.kind === "object" ? words.kinds.transaction : words.kinds[element.kind];

/** How many rows of the results came from it. */
function countOf({ matched, guessed }: Step): string {
  if (matched + guessed === 0) return "";
  const rows = counted(text.parsed.rows, matched + guessed);
  if (guessed === 0) return rows;
  return fill(matched === 0 ? words.guessed : words.someGuessed, { rows });
}

type Props = {
  steps: Steps;
  chosen: Step | null;
  closed: ReadonlySet<ElementId>;
  onLook: (step: Step) => void;
  onToggle: (step: Step) => void;
};

/** The script as JMeter shows it. Only the rows that show are in the page, so the tree itself keeps
 *  the focus and says which row it is on. */
export function ScriptTree({ steps, chosen, closed, onLook, onToggle }: Props) {
  const rows = visible(steps, closed);
  const box = useRef<HTMLDivElement>(null);
  const at = chosen ? rows.indexOf(chosen) : -1;
  // oxlint-disable-next-line react/incompatible-library -- the compiler leaves this component out, and nothing it gives goes to another one
  const list = useVirtualizer({
    count: rows.length,
    getScrollElement: () => box.current,
    estimateSize: () => TREE_ROW,
    getItemKey: (index) => rows[index]?.element.id ?? index,
    overscan: TREE_SPARE,
    // The chosen one stays, or a screen reader would lose it.
    rangeExtractor: (range) => {
      const shown = defaultRangeExtractor(range);
      return at < 0 || shown.includes(at) ? shown : [...shown, at].toSorted((a, b) => a - b);
    },
    directDomUpdates: true,
  });
  useEffect(() => {
    if (at < 0) return undefined;
    list.scrollToIndex(at, { align: "auto" });
    // The tree can reach below the window, and only Chrome moves the page to what has the focus.
    const frame = requestAnimationFrame(() => {
      if (document.activeElement !== box.current) return;
      box.current?.querySelector("[aria-selected=true]")?.scrollIntoView({ block: "nearest" });
    });
    return () => {
      cancelAnimationFrame(frame);
    };
  }, [at, list]);
  return (
    <div
      ref={box}
      role="tree"
      aria-label={words.label}
      aria-activedescendant={chosen ? idOf(chosen) : undefined}
      tabIndex={0}
      onKeyDown={(event) => {
        if (!chosen || event.altKey || event.ctrlKey || event.metaKey) return;
        const done = press(event.key, rows, chosen, closed);
        if (!done) return;
        event.preventDefault();
        if ("go" in done) onLook(done.go);
        else onToggle(done.toggle);
      }}
      className="max-h-150 overflow-auto rounded-m"
    >
      <div ref={list.containerRef} role="none" className="relative">
        {list.getVirtualItems().map(({ index, key }) => {
          const step = rows[index];
          if (!step) return null;
          const { element, inside, level, place } = step;
          const isOpen = !closed.has(element.id);
          return (
            // oxlint-disable-next-line jsx-a11y/click-events-have-key-events, jsx-a11y/interactive-supports-focus -- the tree around it has the focus and the keys
            <div
              key={key}
              ref={list.measureElement}
              data-index={index}
              id={idOf(step)}
              role="treeitem"
              aria-level={level}
              aria-posinset={place}
              aria-setsize={(step.parent?.inside ?? steps.top).length}
              aria-selected={step === chosen}
              aria-expanded={inside.length > 0 ? isOpen : undefined}
              onClick={() => {
                onLook(step);
              }}
              style={{ "--level": level }}
              className={`absolute top-0 left-0 flex min-h-(--control-m) w-full cursor-pointer items-center gap-2 rounded-m py-1 pr-3 step-indent hover:tint-hover aria-selected:bg-surface-selected ${element.enabled ? "" : "text-ink-muted"}`}
            >
              {/* The arrow keys do the same. */}
              <span
                aria-hidden="true"
                className={`flex-none ${inside.length > 0 ? "" : "invisible"} ${isOpen ? "rotate-90" : ""}`}
                onClick={(event) => {
                  event.stopPropagation();
                  onToggle(step);
                }}
              >
                <Icon name="open" />
              </span>
              <span className="min-w-0 flex-1 truncate">
                <span className={element.is_user_action ? "font-semibold" : ""}>
                  {element.name}
                </span>{" "}
                <span className="text-sm text-ink-muted">
                  {element.enabled ? kindOf(step) : fill(words.off, { kind: kindOf(step) })}
                </span>
              </span>
              <span className="flex-none text-sm text-ink-muted tabular-nums">{countOf(step)}</span>
            </div>
          );
        })}
      </div>
    </div>
  );
}

export const position = (step: Step, steps: Steps) =>
  fill(words.position, { number: amount(step.number), all: amount(steps.all.length) });
