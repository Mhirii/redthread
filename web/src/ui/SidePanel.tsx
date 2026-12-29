import {
  type KeyboardEvent,
  type ReactNode,
  type Ref,
  useId,
  useLayoutEffect,
  useRef,
} from "react";

import { isStill, motionStore } from "../state/motion";
import { IconButton } from "./IconButton";

type Props = {
  /** What kind of thing it is, and who made it. */
  top: ReactNode;
  /** What can be set on it, beside the button that closes it. */
  end?: ReactNode;
  /** What it is called. */
  title: string;
  /** What belongs above the tabs. The title is in here too, where it can be edited. */
  head: ReactNode;
  children: ReactNode;
  close: string;
  onClose: () => void;
  ref?: Ref<HTMLElement>;
};

/** The page has its room back at once, and a picture of the panel slides out over it. */
function slideOut(panel: HTMLElement) {
  if (isStill(motionStore.getState())) return;
  const { left, top, width, height } = panel.getBoundingClientRect();
  const picture = panel.cloneNode(true);
  if (!(picture instanceof HTMLElement)) return;
  // A copy starts at the top.
  const scrolled = [...panel.querySelectorAll("*")].map(({ scrollTop }) => scrollTop);
  queueMicrotask(() => {
    // Another one has taken its place.
    if (panel.isConnected || document.querySelector(".side-panel")) return;
    picture.classList.replace("side-panel", "panel-leaves");
    picture.inert = true;
    picture.ariaHidden = "true";
    for (const [side, size] of Object.entries({ left, top, width, height })) {
      picture.style.setProperty(side, `${size}px`);
    }
    picture.addEventListener("animationend", () => {
      picture.remove();
    });
    document.body.append(picture);
    for (const [index, element] of [...picture.querySelectorAll("*")].entries()) {
      const far = scrolled[index] ?? 0;
      if (far > 0) element.scrollTop = far;
    }
  });
}

/** One thing, opened beside a page that stays usable. */
export function SidePanel({ top, end, title, head, children, close, onClose, ref }: Props) {
  const titleId = useId();
  const slot = useRef<HTMLDivElement>(null);
  useLayoutEffect(() => {
    const panel = slot.current?.parentElement;
    return () => {
      if (panel) slideOut(panel);
    };
  }, []);
  const onKeyDown = (event: KeyboardEvent) => {
    // A list or a field inside it closes first.
    if (event.key !== "Escape" || event.defaultPrevented) return;
    event.preventDefault();
    event.stopPropagation();
    onClose();
  };
  return (
    // oxlint-disable-next-line jsx-a11y/no-noninteractive-element-interactions -- Esc closes it from anywhere inside
    <section
      ref={ref}
      tabIndex={-1}
      aria-labelledby={titleId}
      onKeyDown={onKeyDown}
      className="side-panel z-(--layer-panel) flex min-h-0 flex-none flex-col border-l border-border-control bg-surface-panel text-ink focus-visible:-outline-offset-2"
    >
      <div ref={slot} className="flex-none px-5 pt-3">
        <div className="flex items-center gap-2 text-sm text-ink-muted">
          {top}
          <span className="ml-auto flex flex-none items-center gap-1">
            {end}
            <IconButton icon="close" label={close} onClick={onClose} />
          </span>
        </div>
        <h2 id={titleId} className="sr-only">
          {title}
        </h2>
        {head}
      </div>
      {children}
    </section>
  );
}

/** A part of it, under its own small title. */
type PartProps = {
  title: string;
  /** Others beside it have the same title, so it isn't a place to go to. */
  repeats?: boolean | undefined;
  /** Something else leads here, by this name. */
  part?: string;
  children: ReactNode;
};

export function PanelPart({ title, repeats, part, children }: PartProps) {
  const id = useId();
  return (
    <section aria-labelledby={repeats ? undefined : id} className="mb-6">
      <h3 id={id} data-part={part} tabIndex={part ? -1 : undefined} className="mb-2 font-semibold">
        {title}
      </h3>
      {children}
    </section>
  );
}
