/* One suggestion after the other, while the board goes to the card it is about. */
import type { Ref } from "react";

import type { CampaignBoard } from "../api/board";
import { fill, text } from "../text/en";
import { AskToShow } from "../ui/AskToShow";
import { BeforeAfter } from "../ui/BeforeAfter";
import { Button } from "../ui/Button";
import { Icon } from "../ui/Icon";
import { IconButton } from "../ui/IconButton";
import { KeyHint } from "../ui/KeyHint";
import { detailOf, shownWith } from "./detail";
import type { Asked } from "./proposals";
import { Shown } from "./Shown";

const words = text.board.review;
const { askToShow } = text.board;

/** What the toast says. */
export function saidOf({ what }: Asked, accepted: boolean): string {
  if (what === "publish") return accepted ? text.board.panel.saved.public : askToShow.kept;
  if (!accepted) return words.denied;
  return what === "idea" ? words.accepted : words.acceptedChange;
}

type Props = {
  campaign: CampaignBoard;
  asked: Asked;
  /** Which one it is, from 1. */
  at: number;
  all: number;
  onDecide: (accepted: boolean) => void;
  onLater: () => void;
  onOpen: () => void;
  onStop: () => void;
  /** The key for yes only goes there when the client would see it. */
  showButton: Ref<HTMLDivElement>;
};

export function ReviewBar({ campaign, asked, at, all, showButton, ...props }: Props) {
  const { onDecide, onLater, onOpen, onStop } = props;
  const { what, kind, title, why, publish, stale, card, change, unchecked } = asked;
  const detail = what === "publish" && card && !change ? detailOf(campaign, card) : null;
  const { check } = text.board.panel;
  const refused = stale
    ? words.stale
    : unchecked || detail?.blocked === "unchecked"
      ? check.checkFirst
      : detail?.blocked
        ? check.confirmFirst
        : null;
  const name =
    what === "publish"
      ? fill(askToShow.title, { card: title })
      : kind
        ? fill(words.idea, { kind: text.board.kinds[kind], title })
        : title;
  return (
    <section
      aria-label={words.label}
      className="review-bar absolute bottom-16 left-1/2 z-(--layer-review) flex -translate-x-1/2 flex-col rounded-l border border-border-control bg-surface-panel text-ink shadow-float"
    >
      <div
        // oxlint-disable-next-line jsx-a11y/no-noninteractive-tabindex -- long requests scroll, also with keys
        tabIndex={publish ? 0 : undefined}
        className="relative min-h-0 overflow-y-auto px-4 pt-3"
      >
        <div aria-live="polite">
          <div className="flex items-start justify-between gap-3">
            <h2 className="flex min-w-0 items-start gap-2 font-semibold wrap-anywhere">
              <span data-kind-colour={kind ?? "note"} className="kind-ink mt-0.5">
                <Icon name={what === "publish" ? "eye" : (kind ?? "file")} />
              </span>
              {name}
            </h2>
            <span className="flex-none text-sm text-ink-muted tabular-nums">
              {fill(words.place, { at: String(at), all: String(all) })}
            </span>
          </div>
          {publish && (detail || change) ? (
            <div className="mt-3">
              <AskToShow
                words={askToShow}
                what={
                  detail && card ? (
                    <Shown
                      detail={detail}
                      links={shownWith(campaign, card).filter(({ known }) => known)}
                    />
                  ) : (
                    title
                  )
                }
                why={why}
                impact={publish.impact}
                ifHidden={publish.ifHidden}
              />
            </div>
          ) : (
            <>
              {why ? <p className="mt-1.5 text-lg wrap-anywhere">{why}</p> : null}
              {change ? (
                <div className="mt-2">
                  <BeforeAfter {...change} becomes={text.board.reconcile.becomes} />
                </div>
              ) : null}
            </>
          )}
          {refused ? <p className="mt-2 text-symptom">{refused}</p> : null}
        </div>
      </div>
      {/* New buttons for each, so that a second press never answers the next one. */}
      <div key={asked.id} className="flex flex-none flex-wrap items-center gap-2 px-4 py-3">
        {refused ? null : (
          <div ref={showButton}>
            <Button
              look="main"
              onMouseDown={(event) => {
                // In Safari it would also take the focus from the board.
                if (event.detail > 1) event.preventDefault();
              }}
              onClick={({ detail: clicks }) => {
                // The rest of a double click on the one before.
                if (clicks <= 1) onDecide(true);
              }}
            >
              {what === "publish" ? askToShow.accept : words.accept}
              {what === "publish" ? null : <KeyHint>A</KeyHint>}
            </Button>
          </div>
        )}
        <Button
          onClick={() => {
            onDecide(false);
          }}
        >
          {what === "publish" ? askToShow.deny : words.deny}
          <KeyHint>D</KeyHint>
        </Button>
        <Button onClick={onLater}>
          {words.later}
          <KeyHint>S</KeyHint>
        </Button>
        {card ? <Button onClick={onOpen}>{words.open}</Button> : null}
        <span className="ml-auto">
          <IconButton icon="close" label={words.stop} onClick={onStop} />
        </span>
      </div>
    </section>
  );
}
