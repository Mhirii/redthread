import { useRef, useState } from "react";

import type { Written } from "../api/report";
import { fill, text } from "../text/en";

const words = text.report;
/** A part counts as read once its title is this far from the top, in pixels. */
const NEAR_TOP = 60;

/** Which part is read, and the way to another one. */
export function useOutline() {
  const scroller = useRef<HTMLDivElement>(null);
  const [at, setAt] = useState("summary");
  const parts = () => [...(scroller.current?.querySelectorAll<HTMLElement>("[data-part]") ?? [])];
  const onScroll = () => {
    const pane = scroller.current?.querySelector("[data-scrolls]");
    if (!pane) return;
    const { top } = pane.getBoundingClientRect();
    const isAtEnd =
      pane.scrollTop > 0 && pane.scrollTop + pane.clientHeight >= pane.scrollHeight - 1;
    const read = parts().filter(
      (part) => isAtEnd || part.getBoundingClientRect().top - top < NEAR_TOP,
    );
    setAt(read.at(-1)?.dataset["part"] ?? "summary");
  };
  const goTo = (id: string) => {
    const part = parts().find(({ dataset }) => dataset["part"] === id);
    part?.scrollIntoView();
    part?.focus({ preventScroll: true });
  };
  return { scroller, at, onScroll, goTo };
}

type Props = { written: Written; at: string; onGo: (part: string) => void };

/** Every part of the report, and where the reader is. Only where there is room for it. */
export function Outline({ written, at, onGo }: Props) {
  const { parts } = words;
  const findings = written.findings.map(({ card, title }, index) => ({
    id: `finding-${card}`,
    name: fill(words.numbered, { number: String(index + 1), title }),
    below: true,
  }));
  const all = [
    { id: "summary", name: parts.summary, below: false },
    { id: "how", name: parts.how, below: false },
    { id: "results", name: parts.results, below: false },
    { id: "findings", name: parts.findings, below: false },
    ...findings,
    { id: "fixes", name: parts.fixes, below: false },
  ];
  return (
    <nav
      aria-label={words.outline}
      className="on-board relative overflow-y-auto py-6 pr-3 pl-5 max-xl:hidden"
    >
      <ul className="flex flex-col">
        {all.map(({ id, name, below }) => (
          <li key={id}>
            <button
              type="button"
              // Or Safari's Tab key skips it.
              tabIndex={0}
              aria-current={at === id ? "true" : undefined}
              onClick={() => {
                onGo(id);
              }}
              className={`w-full cursor-pointer rounded-m py-2 pr-3 text-left wrap-anywhere text-on-board-muted hover:text-on-board aria-[current]:font-semibold aria-[current]:tint-hover aria-[current]:text-on-board ${below ? "pl-6 text-sm" : "pl-3"}`}
            >
              <span className="line-clamp-2">{name}</span>
            </button>
          </li>
        ))}
      </ul>
    </nav>
  );
}
