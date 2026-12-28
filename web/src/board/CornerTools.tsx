import type { ReactNode, Ref } from "react";

import { text } from "../text/en";
import { Button } from "../ui/Button";

const words = text.board;

type Props = {
  map: ReactNode;
  keys: ReactNode;
  percent: Ref<HTMLSpanElement>;
  onZoom: (closer: boolean) => void;
  onFit: () => void;
};

const panel = "rounded-l border border-border-control bg-surface-panel text-ink shadow-float";

export function CornerTools({ map, keys, percent, onZoom, onFit }: Props) {
  return (
    <div className="absolute bottom-3 left-3 z-(--layer-tools) flex items-end gap-1.5">
      <div className={panel}>
        {map}
        <div className="flex items-center">
          <Button
            look="quiet"
            aria-label={words.zoomOut}
            onClick={() => {
              onZoom(false);
            }}
          >
            −
          </Button>
          <Button look="quiet" onClick={onFit}>
            {words.fit}
          </Button>
          <Button
            look="quiet"
            aria-label={words.zoomIn}
            onClick={() => {
              onZoom(true);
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
