/** One spoke for each minute of a test, as long as its response time. The drawing belongs to that
 *  test. */
export function LineWork({ spokes, look }: { spokes: readonly number[]; look: string }) {
  const lines = spokes.map((spoke, index) => {
    const turn = (index / spokes.length) * 2 * Math.PI;
    const at = (radius: number) =>
      `${(100 + radius * Math.sin(turn)).toFixed(1)} ${(100 - radius * Math.cos(turn)).toFixed(1)}`;
    return `M${at(38)}L${at(38 + 56 * spoke)}`;
  });
  return (
    <svg
      aria-hidden="true"
      viewBox="0 0 200 200"
      fill="none"
      stroke="currentColor"
      strokeWidth="0.7"
      className={`pointer-events-none ${look}`}
    >
      <circle cx="100" cy="100" r="34" />
      <circle cx="100" cy="100" r="30" />
      <path d={lines.join("")} />
    </svg>
  );
}
