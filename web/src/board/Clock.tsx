/* Measurements of one card over the same time, below each other. */
import { useQueries } from "@tanstack/react-query";
import { type PointerEvent, useState } from "react";

import type { Drawing } from "../api/evidence";
import { fill, LOCALE, text } from "../text/en";
import { CLOCK } from "../theme/sizes";
import { PanelPart } from "../ui/SidePanel";
import { readingQuery, useBackend } from "./backend";
import type { FileLook } from "./detail";

const words = text.board.panel.clock;

const times = (options: Intl.DateTimeFormatOptions) =>
  new Intl.DateTimeFormat(LOCALE, {
    hour: "2-digit",
    minute: "2-digit",
    hourCycle: "h23",
    ...options,
  });
const toMinute = times({});
const toSecond = times({ second: "2-digit" });
const number = new Intl.NumberFormat(LOCALE, { maximumFractionDigits: 1 });

type Lane = { id: string; name: string } & Extract<Drawing, { kind: "curve" }>;

/** The last value that was measured by then. */
const valueAt = ({ points, unit }: Lane, time: number) => {
  const [, value = 0] = points.findLast(([at]) => at <= time) ?? points[0] ?? [];
  return `${number.format(value)}${unit === "%" ? "" : " "}${unit}`.trim();
};

function Lanes({ lanes, moment }: { lanes: Lane[]; moment: number | null }) {
  const [width, setWidth] = useState(520);
  const [asked, setAsked] = useState<number | null>(null);
  const measure = (element: HTMLDivElement | null) => {
    if (!element) return undefined;
    const observer = new ResizeObserver(() => {
      setWidth(element.clientWidth);
    });
    observer.observe(element);
    return () => {
      observer.disconnect();
    };
  };
  const all = lanes.flatMap(({ points }) => points.map(([at]) => at));
  const [start, end] = [Math.min(...all), Math.max(...all)];
  const known = moment !== null && moment >= start && moment <= end ? moment : null;
  const now = asked ?? known ?? (start + end) / 2;
  const { left, top, lane: tall, gap } = CLOCK;
  const right = width - CLOCK.right;
  const bottom = top + lanes.length * (tall + gap) - gap;
  const x = (at: number) => left + ((at - start) / (end - start)) * (right - left);
  const follow = (event: PointerEvent<SVGSVGElement>) => {
    const at = event.clientX - event.currentTarget.getBoundingClientRect().left;
    const share = Math.min(1, Math.max(0, (at - left) / (right - left)));
    setAsked(start + share * (end - start));
  };
  const values = lanes.map((lane) =>
    fill(words.at, { name: lane.name, value: valueAt(lane, now) }),
  );
  return (
    <div
      ref={measure}
      className="relative rounded-m has-focus-visible:outline-3 has-focus-visible:outline-offset-2 has-focus-visible:outline-focus"
    >
      <input
        type="range"
        aria-label={words.time}
        aria-valuetext={[toSecond.format(now), ...values].join(", ")}
        min={start}
        max={end}
        step={(end - start) / 40}
        value={now}
        onChange={(event) => {
          setAsked(Number(event.target.value));
        }}
        className="sr-only"
      />
      <svg
        aria-hidden="true"
        width={width}
        height={bottom + 22}
        onPointerMove={follow}
        onPointerLeave={() => {
          setAsked(null);
        }}
        className="clock block"
      >
        {lanes.map((lane, index) => {
          const { id, name, points, limit } = lane;
          const floor = top + index * (tall + gap) + tall;
          const most = Math.max(...points.map(([, value]) => value), limit ?? 0, Number.EPSILON);
          const y = (value: number) => (floor - (value / most) * (tall - 18)).toFixed(1);
          const line = points.map(([at, value]) => `${x(at).toFixed(1)} ${y(value)}`).join("L");
          return (
            <g key={id}>
              <path d={`M${left} ${floor}H${right}`} className="rule" />
              {limit === null ? null : (
                <>
                  <path d={`M${left} ${y(limit)}H${right}`} className="limit" />
                  <text x={left - 6} y={Number(y(limit)) + 4} textAnchor="end">
                    {number.format(limit)}
                  </text>
                </>
              )}
              <path d={`M${line}`} className="line" />
              <text x={left} y={floor - tall + 9} className="name">
                {name}
              </text>
              <text x={left + 150} y={floor - tall + 9} className="now">
                {valueAt(lane, now)}
              </text>
            </g>
          );
        })}
        {known === null ? null : (
          <path d={`M${x(known)} ${top - 6}V${bottom}`} className="moment" />
        )}
        <path d={`M${x(now)} ${top - 6}V${bottom}`} className="cursor" />
        <text
          x={Math.min(right - 26, Math.max(left + 26, x(now)))}
          y="10"
          textAnchor="middle"
          className="now"
        >
          {toSecond.format(now)}
        </text>
        {[0.2, 0.45, 0.7, 0.95].map((share) => {
          const at = start + share * (end - start);
          return (
            <text key={share} x={x(at)} y={bottom + 17} textAnchor="middle">
              {toMinute.format(at)}
            </text>
          );
        })}
      </svg>
    </div>
  );
}

/** Only for two or more that were measured over the same time. */
export function Clock({ files, moment }: { files: readonly FileLook[]; moment: number | null }) {
  const backend = useBackend();
  const curves = files.filter(({ drawn }) => backend.parts.files && drawn === "curve");
  const readings = useQueries({ queries: curves.map((file) => readingQuery(backend, file)) });
  const lanes = curves.flatMap(({ id, title }, index): Lane[] => {
    const reading = readings[index]?.data;
    if (reading?.type !== "drawing" || reading.drawing.kind !== "curve") return [];
    return [{ id, name: title, ...reading.drawing }];
  });
  const first = lanes[0]?.points;
  const meets = ({ points }: Lane) => {
    const [from, to] = [first?.[0]?.[0] ?? 0, first?.at(-1)?.[0] ?? 0];
    return (points[0]?.[0] ?? to) < to && (points.at(-1)?.[0] ?? from) > from;
  };
  const together = lanes.filter(meets).slice(0, CLOCK.most);
  if (together.length < 2) return null;
  return (
    <PanelPart title={words.title}>
      <Lanes lanes={together} moment={moment} />
    </PanelPart>
  );
}
