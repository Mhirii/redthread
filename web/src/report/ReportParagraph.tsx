import { type KeyboardEvent, useEffectEvent, useLayoutEffect, useRef } from "react";

import type { CampaignBoard } from "../api/board";
import type { Sentence } from "../api/report";
import { titleOf } from "../board/detail";
import { fill, text } from "../text/en";
import { Source } from "../ui/Source";

const words = text.report;
/** More of them would hide the text. The others are listed beside the report. */
const MOST_SOURCES = 3;

export type Editing = {
  campaign: CampaignBoard;
  /** The paragraph that is shown beside the report. */
  current: string | null;
  /** The client version shows no sources. */
  sources: boolean;
  onEnter: (sentence: string) => void;
  /** From the paragraph to what stands beside the report. */
  onLeave: () => void;
  /** Null while nothing can be changed. */
  onEdit: ((sentence: string, text: string) => void) | null;
  /** Shows a card beside the text. */
  onSource: (card: string) => void;
};

/** What kind of card it is, or null when it is gone. */
export const kindOf = ({ board }: CampaignBoard, card: string) =>
  board.nodes[card]?.content.kind.type ?? null;

type Props = { sentence: Sentence | undefined; lead?: boolean } & Editing;

/** A sentence or two, tied to the cards behind it, and edited where it stands. */
export function ReportParagraph(props: Props) {
  const { sentence, lead, campaign, current, sources, onEnter, onLeave, onEdit, onSource } = props;
  const box = useRef<HTMLDivElement>(null);
  const save = useEffectEvent(() => {
    const field = box.current?.querySelector<HTMLElement>("[contenteditable]");
    if (!field || !sentence) return;
    const next = field.innerText.trim();
    // A paragraph without words would only be a gap.
    if (next === "") field.textContent = sentence.text;
    else if (next !== sentence.text) onEdit?.(sentence.id, next);
  });
  // Nobody hears a field lose the focus when its page goes away.
  useLayoutEffect(
    () => () => {
      save();
    },
    [],
  );
  if (!sentence) return null;
  const { id, text: written, rests_on, changed } = sentence;
  const [first] = changed;
  const isMarked = first !== undefined;
  const leave = (event: KeyboardEvent) => {
    if (event.key !== "Escape") return;
    event.preventDefault();
    if (event.target === box.current) {
      onLeave();
      return;
    }
    // So that the Tab key goes on from here.
    box.current?.focus();
  };
  return (
    // oxlint-disable-next-line jsx-a11y/no-static-element-interactions -- Esc leaves it from anywhere inside
    <div
      ref={box}
      tabIndex={-1}
      onKeyDown={leave}
      data-sentence={id}
      className={`-mx-4 rounded-m px-4 py-2 wrap-anywhere outline-none has-[[contenteditable]:focus-visible]:outline-3 has-[[contenteditable]:focus-visible]:outline-solid has-[[contenteditable]:focus-visible]:outline-focus ${
        lead ? "title text-2xl" : "text-lg"
      } ${current === id ? "tint-hover" : ""} ${isMarked ? "border-l-3 border-symptom pl-3.25" : ""}`}
    >
      {onEdit ? (
        <span
          // oxlint-disable-next-line jsx-a11y/prefer-tag-over-role -- fields can't stand in a line with what follows them
          role="textbox"
          aria-multiline="true"
          aria-label={words.paragraph}
          tabIndex={0}
          contentEditable="plaintext-only"
          suppressContentEditableWarning
          spellCheck={false}
          onFocus={() => {
            onEnter(id);
          }}
          onBlur={save}
          className="whitespace-pre-line outline-none"
        >
          {written}
        </span>
      ) : (
        <button
          type="button"
          // Or Safari's Tab key skips it.
          tabIndex={0}
          aria-expanded={current === id}
          onClick={() => {
            onEnter(id);
          }}
          className="inline cursor-pointer rounded-s text-left whitespace-pre-line"
        >
          {written}
        </button>
      )}
      {(sources ? rests_on : []).slice(0, MOST_SOURCES).map((card) => {
        const kind = kindOf(campaign, card);
        if (!kind || kind === "evidence") return null;
        const name = fill(words.source, {
          kind: text.board.kinds[kind],
          name: titleOf(campaign, card),
        });
        return (
          <Source
            key={card}
            kind={kind}
            name={name}
            onOpen={() => {
              onSource(card);
            }}
          />
        );
      })}
      {isMarked ? (
        <p className="mt-1 font-ui text-sm font-medium text-symptom">
          {kindOf(campaign, first)
            ? fill(words.changed, { card: titleOf(campaign, first) })
            : words.gone}
        </p>
      ) : null}
    </div>
  );
}
