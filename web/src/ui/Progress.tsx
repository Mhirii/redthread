import { Progress as BaseProgress } from "@base-ui/react/progress";

import { text } from "../text/en";

/** For work whose end is known. */
export function ProgressBar({ label, percent }: { label: string; percent: number }) {
  return (
    <BaseProgress.Root value={percent} locale={text.locale} className="grid grid-cols-2 gap-y-2">
      <BaseProgress.Label className="font-semibold">{label}</BaseProgress.Label>
      <BaseProgress.Value className="text-right text-sm text-ink-muted tabular-nums" />
      <BaseProgress.Track className="col-span-2 h-1.5 overflow-hidden rounded-full bg-border-soft">
        <BaseProgress.Indicator className="h-full bg-info transition-all duration-(--speed-slow) ease-linear" />
      </BaseProgress.Track>
    </BaseProgress.Root>
  );
}

/** For work whose end isn't known. It says what is happening right now. */
export function Busy({ children }: { children: string }) {
  return (
    <output className="flex items-center gap-2 font-medium text-info">
      <span className="size-2 pulsing rounded-full bg-info" />
      {children}
    </output>
  );
}
