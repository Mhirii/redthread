const tones = {
  plain: "bg-on-board",
  good: "bg-good",
  look: "bg-symptom",
  news: "bg-info",
} as const;

/** A label on the corner of a card, while something about it is under review. */
export function Tag({ tone = "plain", children }: { tone?: keyof typeof tones; children: string }) {
  return (
    <span
      className={`absolute -top-3 right-3 rounded-full px-2 py-0.5 text-sm font-semibold text-on-tag shadow-card ${tones[tone]}`}
    >
      {children}
    </span>
  );
}
