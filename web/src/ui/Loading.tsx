/** Grey lines in the place of what a page is about to show. `words` is for screen readers. */
export function Loading({ words }: { words: string }) {
  return (
    <output className="grid gap-2 opacity-100 transition-opacity delay-(--speed-wait) duration-(--speed-fast) starting:opacity-0">
      <span className="sr-only">{words}</span>
      <span className="h-3.5 w-1/2 pulsing rounded-s bg-border-soft" />
      <span className="h-3.5 pulsing rounded-s bg-border-soft" />
      <span className="h-3.5 w-4/5 pulsing rounded-s bg-border-soft" />
    </output>
  );
}
