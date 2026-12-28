import type { MouseEvent, ReactNode, Ref } from "react";

import { text } from "../text/en";
import { Button } from "../ui/Button";
import { IconButton } from "../ui/IconButton";

const words = text.board;

type Props = {
  map: ReactNode;
  keys: ReactNode;
  /** Null on a board that can't be changed. */
  steps: { canUndo: boolean; canRedo: boolean; onUndo: () => void; onRedo: () => void } | null;
  percent: Ref<HTMLSpanElement>;
  onZoom: (closer: boolean) => void;
  onFit: () => void;
  /** Null while nobody placed anything. */
  onTidy: (() => void) | null;
  /** The button of the loose files, if there can be any. */
  loose: ReactNode;
  onNewCard: (() => void) | null;
  /** With the mouse. The arrow keys should then still move on the board. */
  onClicked: () => void;
};

const panel = "rounded-l border border-border-control bg-surface-panel text-ink shadow-float";

export function CornerTools({ map, keys, percent, onZoom, onFit, onClicked, ...props }: Props) {
  const { steps, onTidy, loose, onNewCard } = props;
  /** A key's press counts no clicks. */
  const after = (event: MouseEvent, action: () => void) => {
    action();
    if (event.detail > 0) onClicked();
  };
  return (
    <div className="absolute bottom-3 left-3 z-(--layer-tools) flex items-end gap-1.5">
      <div className={panel}>
        {map}
        <div className="flex items-center">
          <Button
            look="quiet"
            aria-label={words.zoomOut}
            onClick={(event) => {
              after(event, () => {
                onZoom(false);
              });
            }}
          >
            −
          </Button>
          <Button
            look="quiet"
            onClick={(event) => {
              after(event, onFit);
            }}
          >
            {words.fit}
          </Button>
          <Button
            look="quiet"
            aria-label={words.zoomIn}
            onClick={(event) => {
              after(event, () => {
                onZoom(true);
              });
            }}
          >
            +
          </Button>
          <span ref={percent} className="w-13 px-2 text-sm text-ink-muted tabular-nums" />
        </div>
      </div>
      {steps ? (
        <div className={`flex ${panel}`}>
          <IconButton
            icon="undo"
            label={words.undo}
            idle={!steps.canUndo}
            onClick={(event) => {
              after(event, steps.onUndo);
            }}
          />
          <IconButton
            icon="redo"
            label={words.redo}
            idle={!steps.canRedo}
            onClick={(event) => {
              after(event, steps.onRedo);
            }}
          />
        </div>
      ) : null}
      {loose ? <div className={panel}>{loose}</div> : null}
      {onNewCard ? (
        <div className={panel}>
          <Button look="quiet" onClick={onNewCard}>
            {words.adding.card.open}
          </Button>
        </div>
      ) : null}
      <div className={panel}>{keys}</div>
      {onTidy ? (
        <div className={panel}>
          <Button
            look="quiet"
            onClick={(event) => {
              after(event, onTidy);
            }}
          >
            {words.tidy.name}
          </Button>
        </div>
      ) : null}
    </div>
  );
}
