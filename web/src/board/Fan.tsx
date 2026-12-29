/* The files under a card, and what failed because of it, dealt out like a hand of cards. */
import { type KeyboardEvent, type ReactNode, useEffect, useRef, useState } from "react";

import type { AnalysisResult } from "../generated/analysis/AnalysisResult";
import { fill, LOCALE, text } from "../text/en";
import { FAN } from "../theme/sizes";
import { FAN_WAITS } from "../theme/times";
import type { Detail } from "./detail";
import { EvidenceFile } from "./EvidenceFile";
import { deal, type Hand } from "./deal";
import { dealt, type Rest, type Stand } from "./hands";
import { cardElementId } from "./nodes";

const words = text.board.fan;
const number = new Intl.NumberFormat(LOCALE);

/** Far out the stack isn't drawn, and the card stands in for it. */
function stackOf(card: string): DOMRect | null {
  const element = document.getElementById(cardElementId(card));
  const stack = element?.querySelector(".stack")?.getBoundingClientRect();
  return stack?.height ? stack : (element?.getBoundingClientRect() ?? null);
}

/** About how tall the card of a failed action gets. Only the browser knows it exactly. */
function roomFor({ name, count, skipped, requests }: Stand): number {
  const more = requests ? 1 : count > 0 && skipped ? 1 : 0;
  const lines = Math.ceil(name.length / FAN.letters) - 1 + more;
  return FAN.short + Math.max(0, lines) * FAN.line;
}

/** How often an action failed, and how often it never ran because of that. */
function Failed({ name, count, skipped = 0, requests }: Stand) {
  const failures = fill(words.failure, { count: number.format(count) });
  const never = fill(words.skipped, { count: number.format(skipped) });
  const onlySkipped = count === 0 && skipped > 0;
  return (
    <>
      <span className="block font-medium wrap-anywhere">{name}</span>
      {requests ? (
        <span className="block text-sm text-ink-muted tabular-nums">
          {fill(words.requests, { count: number.format(requests) })}
        </span>
      ) : null}
      <span className="mt-1 block text-xl text-cause tabular-nums">
        {onlySkipped ? never : failures}
      </span>
      <span className="block text-sm text-ink-muted">
        {onlySkipped ? words.because : words.failed}
      </span>
      {skipped > 0 && !onlySkipped && !requests ? (
        <span className="block text-sm text-ink-muted tabular-nums">{never}</span>
      ) : null}
    </>
  );
}

/** Stands for all that has no card of its own. */
const More = ({ count }: { count: number }) => (
  <>
    <span className="block text-xl tabular-nums">
      {fill(words.more, { count: number.format(count) })}
    </span>
    <span className="mt-1 block text-sm text-ink-muted">{words.showAll}</span>
  </>
);

/** What a card leads to: its file, or the part of the opened card with the rest. */
export type Picked = { file?: string; at?: Rest; row?: string };

type Props = {
  detail: Detail;
  /** What puts requests under their user action. */
  elements: AnalysisResult["elements"];
  /** The board, which the fan stays inside of. */
  bounds: () => DOMRect | undefined;
  byKey: boolean;
  onPick: (picked: Picked, byKey: boolean) => void;
  /** It is gone. */
  onClosed: () => void;
};

export function Fan({ detail, elements, bounds, byKey, onPick, onClosed }: Props) {
  const [hand, setHand] = useState<Hand | null>(null);
  const [up, setUp] = useState<number | null>(byKey ? 0 : null);
  const [leaving, setLeaving] = useState(false);
  const [picked, setPicked] = useState<number | null>(null);
  const cards = useRef<(HTMLButtonElement | null)[]>([]);
  const { id, title } = detail;
  // An open fan stays as it is, also when they come later.
  const [known] = useState(elements);
  const { files, failed, rest } = dealt(detail, known);
  const count = files.length + failed.length + (rest ? 1 : 0);
  const tallest = Math.max(FAN.short, ...failed.map(roomFor));
  const height = files.length > 0 ? Math.max(FAN.height, tallest) : tallest;

  const place = (element: HTMLDivElement | null) => {
    const board = bounds();
    const stack = stackOf(id);
    if (!element || hand) return;
    if (board && stack) setHand(deal(stack, board, count, height));
    else onClosed();
  };
  const lift = (index: number) => {
    setUp(index);
    cards.current[index]?.focus({ preventScroll: true });
  };
  useEffect(() => {
    if (hand && byKey) cards.current[0]?.focus({ preventScroll: true });
  }, [hand, byKey]);

  // It folds once the mouse has left both the cards and their stack.
  useEffect(() => {
    if (byKey) return undefined;
    let away: ReturnType<typeof setTimeout> | undefined;
    const watch = (event: PointerEvent) => {
      if (event.pointerType !== "mouse") return;
      const { target, clientX: x, clientY: y } = event;
      const stack = stackOf(id);
      // Also on the way from one to the other.
      const top = Math.min(stack?.top ?? 0, hand?.top ?? 0);
      const bottom = Math.max(stack?.bottom ?? 0, hand?.top ?? 0) + FAN.below;
      const onStack = stack && x > stack.left && x < stack.right && y > top && y < bottom;
      if (onStack || (target instanceof Element && target.closest(".fan-card"))) {
        clearTimeout(away);
        away = undefined;
      } else {
        away ??= setTimeout(() => {
          setLeaving(true);
        }, FAN_WAITS.close);
      }
    };
    document.addEventListener("pointermove", watch);
    return () => {
      clearTimeout(away);
      document.removeEventListener("pointermove", watch);
    };
  }, [byKey, id, hand]);

  // Opened with the mouse, the focus is still somewhere else.
  useEffect(() => {
    // The keys belong to the opened card by then.
    if (leaving) return undefined;
    const press = (event: globalThis.KeyboardEvent) => {
      if (event.key !== "Escape") return;
      event.preventDefault();
      event.stopPropagation();
      setLeaving(true);
    };
    document.addEventListener("keydown", press, true);
    return () => {
      document.removeEventListener("keydown", press, true);
    };
  }, [leaving]);

  const onKeyDown = (event: KeyboardEvent) => {
    const steps: Record<string, number> = {
      ArrowRight: 1,
      ArrowDown: 1,
      ArrowLeft: -1,
      ArrowUp: -1,
    };
    const step = event.key === "Tab" ? (event.shiftKey ? -1 : 1) : steps[event.key];
    if (step) lift(((up ?? 0) + step + count) % count);
    else return;
    event.preventDefault();
    event.stopPropagation();
  };

  const faces: { id: string; picked: Picked; face: ReactNode }[] = [
    ...files.map((file, index) => ({
      id: file.id,
      picked: { file: file.id },
      face: <EvidenceFile small file={file} number={index + 1} />,
    })),
    ...failed.map((action) => ({
      id: action.id,
      picked:
        action.requests && action.rows[0] ? { at: "failed" as const, row: action.rows[0].id } : {},
      face: <Failed {...action} />,
    })),
    ...(rest ? [{ id: "rest", picked: { at: rest.at }, face: <More count={rest.count} /> }] : []),
  ];
  return (
    // oxlint-disable-next-line jsx-a11y/no-noninteractive-element-interactions -- the keys move through its cards
    <div
      ref={place}
      // oxlint-disable-next-line jsx-a11y/prefer-tag-over-role -- that tag always takes the focus
      role="dialog"
      aria-modal="true"
      aria-label={fill(words.label, { card: title })}
      tabIndex={-1}
      onKeyDown={onKeyDown}
      onAnimationEnd={(event) => {
        if (leaving && ["fan-fold", "fan-pick"].includes(event.animationName)) onClosed();
      }}
      data-leaving={leaving || undefined}
      className="fan fixed inset-0 z-(--layer-fan) overflow-hidden outline-none"
    >
      <div
        aria-hidden="true"
        className="fan-veil"
        onClick={() => {
          setLeaving(true);
        }}
      />
      {hand
        ? faces.map(({ id: key, picked: leads, face }, index) => {
            const isShort = leads.file === undefined;
            const apart = up === null || up === index ? 0 : index - up;
            const aside = apart
              ? Math.sign(apart) * Math.max(0, FAN.aside - Math.abs(apart) * 9)
              : 0;
            return (
              <button
                key={key}
                ref={(element) => {
                  cards.current[index] = element;
                }}
                type="button"
                data-up={up === index || undefined}
                data-picked={picked === index || undefined}
                onPointerEnter={(event) => {
                  if (event.pointerType === "mouse") setUp(index);
                }}
                onPointerLeave={(event) => {
                  if (event.pointerType === "mouse") setUp(null);
                }}
                onClick={(event) => {
                  setPicked(index);
                  setLeaving(true);
                  onPick(leads, event.detail === 0);
                }}
                className="fan-card grid cursor-pointer rounded-m"
                style={{
                  "--turn": `${hand.turns[index] ?? 0}deg`,
                  "--index": index,
                  "--from-x": hand.from.x,
                  "--from-y": hand.from.y,
                  "--aside": aside,
                  "--clear": apart > 0 ? FAN.clear : 0,
                  left: hand.left,
                  top: hand.top,
                  width: FAN.width,
                  ...(isShort ? { minHeight: FAN.short } : { height: FAN.height }),
                }}
              >
                <div className={isShort ? "fan-face file-short" : "fan-face"}>{face}</div>
              </button>
            );
          })
        : null}
    </div>
  );
}

/** Opens a stack that the mouse rests on, and never while something is held. */
export function useStackHover(
  onRest: (card: string) => void,
  /** The mouse came to a card, which its stack is on. */
  onReach: (card: string) => void,
) {
  const reached = useRef<string | undefined>(undefined);
  const waiting = useRef<{ card: string; timer: ReturnType<typeof setTimeout> } | null>(null);
  const stop = () => {
    clearTimeout(waiting.current?.timer);
    waiting.current = null;
  };
  useEffect(
    () => () => {
      clearTimeout(waiting.current?.timer);
    },
    [],
  );
  return {
    onPointerMove: (event: { target: EventTarget; pointerType: string; buttons: number }) => {
      const { target, pointerType, buttons } = event;
      if (pointerType !== "mouse") return;
      const stack = target instanceof Element ? target.closest(".stack") : null;
      const near =
        target instanceof Element
          ? target.closest<HTMLElement>("[data-card]")?.dataset["card"]
          : undefined;
      if (near && near !== reached.current) onReach(near);
      reached.current = near;
      const card =
        buttons === 0 ? stack?.closest<HTMLElement>("[data-card]")?.dataset["card"] : undefined;
      if (waiting.current?.card === card) return;
      stop();
      if (!card) return;
      const timer = setTimeout(() => {
        waiting.current = null;
        onRest(card);
      }, FAN_WAITS.open);
      waiting.current = { card, timer };
    },
    onPointerLeave: stop,
  };
}
