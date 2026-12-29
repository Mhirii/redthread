type Values = readonly (number | null)[];

type Props = {
  at: readonly number[];
  users: Values;
  time: Values;
  /** The largest of each in all charts beside it, so that they can be compared. */
  most: { users: number; time: number };
};

const WIDTH = 100;
const HEIGHT = 32;
/** Every fiftieth of its width is enough for a chart this small. */
const POINTS = 50;

/** The largest of each part, so that a short peak stays. */
function thin(at: readonly number[], values: Values) {
  const end = Math.max(at.at(-1) ?? 0, 1);
  const parts = new Map<number, number>();
  for (const [index, value] of values.entries()) {
    if (value === null) continue;
    const part = Math.round(((at[index] ?? 0) / end) * POINTS);
    parts.set(part, Math.max(parts.get(part) ?? 0, value));
  }
  return [...parts].toSorted(([a], [b]) => a - b);
}

const lineOf = (points: readonly [number, number][], most: number) =>
  points
    .map(([part, value]) => {
      const x = (part / POINTS) * WIDTH;
      return `${x.toFixed(1)} ${(HEIGHT - 1 - (value / Math.max(most, 1)) * (HEIGHT - 2)).toFixed(1)}`;
    })
    .join("L");

/** A run at a glance: the users as an area, and the response time as a line. What it shows is said
 *  beside it. */
export function SmallChart({ at, users, time, most }: Props) {
  const area = thin(at, users);
  const line = thin(at, time);
  const x = (part = 0) => ((part / POINTS) * WIDTH).toFixed(1);
  return (
    <svg
      aria-hidden="true"
      viewBox={`0 0 ${WIDTH} ${HEIGHT}`}
      preserveAspectRatio="none"
      className="h-10 w-full overflow-visible"
    >
      {area.length > 1 ? (
        <path
          d={`M${x(area[0]?.[0])} ${HEIGHT}L${lineOf(area, most.users)}L${x(area.at(-1)?.[0])} ${HEIGHT}Z`}
          className="fill-hypothesis opacity-25"
        />
      ) : null}
      {line.length > 1 ? (
        <path
          d={`M${lineOf(line, most.time)}`}
          vectorEffect="non-scaling-stroke"
          strokeWidth="1.5"
          strokeLinejoin="round"
          className="fill-none stroke-change"
        />
      ) : null}
    </svg>
  );
}
