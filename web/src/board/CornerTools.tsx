import type { MouseEvent, ReactNode, Ref } from "react";

import { text } from "../text/en";
import { Button } from "../ui/Button";

const words = text.board;

type Props = {
  map: ReactNode;
  keys: ReactNode;
  percent: Ref<HTMLSpanElement>;
  onZoom: (closer: boolean) => void;
  onFit: () => void;
  /** With the mouse. The arrow keys should then still move on the board. */
  onClicked: () => void;
};

const panel = "rounded-l border border-border-control bg-surface-panel text-ink shadow-float";

export function CornerTools({ map, keys, percent, onZoom, onFit, onClicked }: Props) {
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
      <div className={panel}>{keys}</div>
    </div>
  );
}
