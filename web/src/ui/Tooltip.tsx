import { Tooltip as BaseTooltip } from "@base-ui/react/tooltip";
import type { ReactElement } from "react";

import { TOOLTIP_WAITS } from "../theme/times";

/** A few words about the control inside it. Nobody may need them to finish a task. */
export function Tooltip({ words, children }: { words: string; children: ReactElement }) {
  return (
    <BaseTooltip.Root>
      <BaseTooltip.Trigger delay={TOOLTIP_WAITS} render={children} />
      {/* A screen reader has the control's own name already. */}
      <BaseTooltip.Portal aria-hidden>
        <BaseTooltip.Positioner sideOffset={8} className="z-(--layer-menu)">
          <BaseTooltip.Popup className="rounded-m bg-surface-inverse px-3 py-1.5 text-sm text-on-inverse shadow-float transition-opacity duration-(--speed-fast) data-ending-style:opacity-0 data-starting-style:opacity-0">
            {words}
          </BaseTooltip.Popup>
        </BaseTooltip.Positioner>
      </BaseTooltip.Portal>
    </BaseTooltip.Root>
  );
}
