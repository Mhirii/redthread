import { type PointerEvent, type ReactNode, useRef } from "react";

import { amountText } from "../board/amounts";
import { fill, LOCALE, text } from "../text/en";
import { hour, moment } from "../text/when";
import { roundUp } from "./measured";

const words = text.results.chart;

/** Which colour means what never changes. */
const LOOKS = {
  users: { ink: "text-hypothesis", stroke: "stroke-hypothesis", mark: "bg-hypothesis" },
  time: { ink: "text-change", stroke: "stroke-change", mark: "bg-change" },
  hits: { ink: "text-info", stroke: "stroke-info", mark: "bg-info" },
  /** Of another tool. */
  metric: { ink: "text-info", stroke: "stroke-info", mark: "bg-info" },
  errors: { ink: "text-cause", stroke: "stroke-cause", mark: "bg-cause" },
} as const;
const TINTS = { change: "bg-change", good: "bg-good", muted: "bg-ink-muted" } as const;

export type Tone = "cause" | "symptom" | "muted";
const TONES: Record<Tone, { bar: string; edge: string }> = {
  cause: { bar: "bg-cause", edge: "border-cause" },
  symptom: { bar: "bg-symptom", edge: "border-symptom" },
  muted: { bar: "bg-ink-muted", edge: "border-ink-muted" },
};

export type ChartLine = {
  what: keyof typeof LOOKS;
  name: string;
  /** Without a side, it has no axis and stays at the bottom. */
  side: "left" | "right" | null;
  /** Response times are in milliseconds. Null when nothing was measured. */
  values: readonly (number | null)[];
  /** A dashed line at what is allowed, when it isn't far above the values. */
  limit?: { value: number; name: string } | null;
};

/** The name of a limit stands at the right, where an edge this late would cover it. */
const AT_NAME = 0.75;

/** Something that went wrong, as a bar on the same time. */
export type ChartSpan = {
  id: string;
  /** Null when nothing else has the same number. */
  number: number | null;
  name: string;
  from: number;
  to: number;
  tone: Tone;
};

/** A phase, or a time that is left out of the numbers. Without a name, it is only shaded. */
export type ChartPart = { from: number; to: number; name: string; tint: keyof typeof TINTS };

type Props = {
  /** One sentence that says what the chart shows. */
  label: string;
  start: number;
  lasts: number;
  /** When each value was measured, in milliseconds since the start. */
  at: readonly number[];
  lines: readonly ChartLine[];
  parts?: readonly ChartPart[];
  /** Under the chart, on the same time. */
  spans?: readonly ChartSpan[];
  /** Makes each of them a button. */
  onSpan?: ((id: string, how: { byKey: boolean }) => void) | undefined;
  /** This time stands out. */
  marked?: { from: number; to: number } | null;
  /** A picture, such as on a slide. Nothing in it can be pressed. */
  still?: boolean;
  /** One of several under each other. Its name is above it. */
  low?: boolean;
  /** The last of the edges in `children`, in milliseconds since the start. */
  lastEdge?: number | undefined;
  /** Lies over the lines, such as the edges of the phases. */
  children?: ReactNode;
};

/** The drawing is stretched to the room there is, so these are parts of the whole. */
const WIDTH = 1000;
const HEIGHT = 100;
const QUARTERS = [0, 0.25, 0.5, 0.75, 1];
const HALVES = [0, 0.5, 1];
/** How much of the height is for what has no axis. */
const BOTTOM = 0.25;
/** A limit that is further away would press the line flat. */
const isNear = (limit: number, highest: number) => limit <= highest * 3;
const LATE = 0.6;

const whole = new Intl.NumberFormat(LOCALE, { maximumFractionDigits: 1 });
function written(what: ChartLine["what"], value: number | null) {
  if (value === null) return words.none;
  return what === "time" ? amountText({ type: "time", millis: value }) : whole.format(value);
}

const share = (part: number, all: number) => `${((part / all) * 100).toFixed(2)}%`;
/** Less than one of something in a second is close to none, and looks like it. Files that lie weeks
 *  apart have more values than one call can take. */
function mostOf({ what, values, side, limit }: ChartLine): number {
  const highest = values.reduce<number>(
    (most, value) => Math.max(most, value ?? 0),
    what === "time" ? 0 : 1,
  );
  if (side === null) return highest / BOTTOM;
  return roundUp(limit && isNear(limit.value, highest) ? Math.max(limit.value, highest) : highest);
}

function LimitLine({ line, before }: { line: ChartLine; before: number }) {
  const { limit } = line;
  const most = mostOf(line);
  if (!limit || limit.value > most) return null;
  return (
    <div
      aria-hidden="true"
      className="pointer-events-none absolute inset-x-0 border-t border-dashed border-ink-muted"
      style={{ top: share(most - limit.value, most) }}
    >
      <span
        className="absolute bottom-0.5 mr-1.5 rounded-s bg-surface-panel px-1 text-sm text-ink-muted"
        style={{
          right: before > AT_NAME ? `calc(${share(1 - before, 1)} + var(--spacing) * 2)` : 0,
        }}
      >
        {limit.name}
      </span>
    </div>
  );
}

type RowProps = Pick<Props, "onSpan" | "start" | "lasts"> & { span: ChartSpan };

/** The number is where the bar begins. The name comes after it, or before it when that is too late in
 *  the run for a name. */
function SpanRow({ span, start, lasts, onSpan }: RowProps) {
  const { id, number, name, from, to, tone } = span;
  const isLate = from / lasts > LATE;
  const mark = number === null ? "0%" : "var(--spacing) * 7";
  const place = isLate
    ? { right: `max(0%, ${share(lasts - from, lasts)} - ${mark})` }
    : { left: share(from, lasts) };
  const bar = (
    <>
      <span
        className={`absolute inset-y-0.5 min-w-1 rounded-s opacity-30 ${TONES[tone].bar}`}
        style={{ left: share(from, lasts), width: share(to - from, lasts) }}
      />
      <span
        className={`absolute inset-y-0 flex max-w-1/2 items-center gap-1.5 px-1 ${isLate ? "flex-row-reverse" : ""}`}
        style={place}
      >
        {number === null ? null : <NumberMark number={number} tone={tone} />}
        <span className="truncate font-semibold">{name}</span>
      </span>
    </>
  );
  if (!onSpan) return <div className="relative h-6 text-sm">{bar}</div>;
  return (
    <button
      type="button"
      aria-label={fill(words.span, { name, start: hour(start + from), end: hour(start + to) })}
      onClick={({ detail }) => {
        onSpan(id, { byKey: detail === 0 });
      }}
      className="relative block h-6 w-full cursor-pointer rounded-s text-sm hover:tint-hover"
    >
      {bar}
    </button>
  );
}

/** The same number and colour in the list and in the chart. */
export function NumberMark({ number, tone }: { number: number; tone: Tone }) {
  return (
    <span
      className={`flex h-5 min-w-5 flex-none items-center justify-center rounded-full border-2 bg-surface-panel px-1 text-sm font-semibold text-ink tabular-nums ${TONES[tone].edge}`}
    >
      {number}
    </span>
  );
}

function pathOf({ values }: ChartLine, at: readonly number[], lasts: number, most: number) {
  const places = values.flatMap((value, index) => {
    // The line goes on to the next value, or rare ones wouldn't show at all.
    if (value === null) return [];
    const x = (((at[index] ?? 0) / lasts) * WIDTH).toFixed(1);
    return [{ x, y: (HEIGHT - (value / most) * HEIGHT).toFixed(2) }];
  });
  const [first] = places;
  if (!first) return null;
  const line = `M${places.map(({ x, y }) => `${x} ${y}`).join("L")}`;
  return { line, area: `${line}V${HEIGHT}H${first.x}Z` };
}

function Axis({ line, low }: { line: ChartLine; low: boolean }) {
  const most = mostOf(line);
  const left = line.side === "left";
  return (
    <div
      aria-hidden="true"
      className={`w-15 flex-none text-sm ${LOOKS[line.what].ink} ${left ? "pr-1.5 text-right" : "pl-1.5"}`}
    >
      {line.what === "metric" ? (
        <div className="h-6" />
      ) : (
        <div className={`font-semibold whitespace-nowrap ${low ? "h-6" : "h-8"}`}>
          {words.axes[line.what]}
        </div>
      )}
      <div className={`relative ${low ? "h-20" : "h-40"}`}>
        {HALVES.map((part) => (
          <span
            key={part}
            className={`absolute -translate-y-1/2 whitespace-nowrap ${left ? "right-0" : "left-0"}`}
            style={{ top: share(1 - part, 1) }}
          >
            {part === 0 ? "0" : written(line.what, most * part)}
          </span>
        ))}
      </div>
    </div>
  );
}

/** Users, response time, hits and errors over the time of a run. */
export function RunChart({
  label,
  start,
  lasts,
  at,
  lines,
  parts,
  spans,
  onSpan,
  marked = null,
  still,
  low = false,
  lastEdge = 0,
  children,
}: Props) {
  const chart = useRef<HTMLElement>(null);
  const last = Math.max(0, at.length - 1);
  const says = (place: number) => [
    moment(start + (at[place] ?? 0)),
    ...lines.map(({ what, values }) => written(what, values[place] ?? null)),
  ];
  const inWords = (place: number) => {
    const [time = "", ...values] = says(place);
    const said = lines.map(({ name }, index) => `${name} ${values[index]}`);
    return `${time}. ${said.join(", ")}`;
  };
  // Follows the mouse, so it doesn't go through React.
  const look = (place: number | null) => {
    if (!chart.current) return;
    const cursor = chart.current.querySelector<HTMLElement>("[data-cursor]");
    const slider = chart.current.querySelector<HTMLInputElement>("input[type=range]");
    if (!cursor || !slider) return;
    const values = place === null ? [] : says(place);
    for (const [index, shown] of [...chart.current.querySelectorAll("[data-value]")].entries()) {
      shown.textContent = values[index] ?? "";
    }
    cursor.hidden = place === null;
    if (place === null) return;
    cursor.style.left = share(at[place] ?? 0, lasts);
    slider.value = String(place);
    slider.setAttribute("aria-valuetext", inWords(place));
  };
  const follow = ({ clientX, currentTarget }: PointerEvent<HTMLElement>) => {
    const { left: from, width } = currentTarget.getBoundingClientRect();
    const time = ((clientX - from) / width) * lasts;
    const next = at.findIndex((one) => one >= time);
    look(next === -1 ? last : next);
  };
  const left = lines.filter(({ side }) => side === "left");
  const right = lines.filter(({ side }) => side === "right");
  return (
    <figure ref={chart} className={`flex flex-col ${low ? "gap-1" : "gap-2"}`}>
      <div className="overflow-x-auto">
        <div
          className={`flex ${low && right.length === 0 ? "pr-15" : ""} ${lines.length > 2 ? "min-w-140" : "min-w-70"}`}
        >
          {left.map((line) => (
            <Axis key={line.what} line={line} low={low} />
          ))}
          <div className="min-w-0 flex-1">
            <div
              aria-hidden="true"
              className={`relative text-sm font-semibold ${low ? "h-6" : "h-8"}`}
            >
              {parts?.map(({ from, to, name }) => (
                <span
                  key={`${from} ${name}`}
                  // A name without enough room goes to the second line, which is cut off.
                  className="absolute flex h-5 flex-wrap justify-center overflow-hidden"
                  style={{ left: share(from, lasts), width: share(to - from, lasts) }}
                >
                  <span className="h-5 w-px" />
                  <span className="whitespace-nowrap">{name}</span>
                </span>
              ))}
            </div>
            <div
              // Around the edges of the phases too, which lie on top.
              className={`relative rounded-s has-[>input:focus-visible]:outline-3 has-[>input:focus-visible]:outline-offset-2 has-[>input:focus-visible]:outline-focus ${low ? "h-20" : "h-40"}`}
              onPointerDown={follow}
              onPointerMove={follow}
              onPointerLeave={() => {
                look(null);
              }}
            >
              {parts?.map(({ from, to, name, tint }) => (
                <div
                  key={`${from} ${name}`}
                  className={`absolute inset-y-0 opacity-15 ${TINTS[tint]}`}
                  style={{ left: share(from, lasts), width: share(to - from, lasts) }}
                />
              ))}
              {marked ? (
                <div
                  data-marked
                  className="absolute inset-y-0 border-x-2 border-symptom"
                  style={{
                    left: share(marked.from, lasts),
                    width: share(marked.to - marked.from, lasts),
                  }}
                >
                  <div className="size-full bg-symptom opacity-20" />
                </div>
              ) : null}
              <svg
                aria-hidden="true"
                viewBox={`0 0 ${WIDTH} ${HEIGHT}`}
                preserveAspectRatio="none"
                className="absolute inset-0 size-full overflow-visible fill-none"
              >
                {QUARTERS.map((part) => (
                  <path
                    key={part}
                    d={`M0 ${part * HEIGHT}H${WIDTH}`}
                    className={part === 1 ? "stroke-border-field" : "stroke-border-soft"}
                    vectorEffect="non-scaling-stroke"
                  />
                ))}
                {lines.map((line) => {
                  const path = pathOf(line, at, lasts, mostOf(line));
                  if (!path) return null;
                  return (
                    <g key={line.what} className={LOOKS[line.what].stroke}>
                      {line.what === "users" ? (
                        <path d={path.area} className="fill-hypothesis stroke-none opacity-10" />
                      ) : null}
                      {line.side === null ? (
                        <path d={path.area} className="fill-cause stroke-none opacity-40" />
                      ) : null}
                      <path
                        d={path.line}
                        strokeWidth={line.what === "hits" ? 1.5 : 2}
                        strokeLinejoin="round"
                        vectorEffect="non-scaling-stroke"
                      />
                    </g>
                  );
                })}
              </svg>
              {lines.map((line) => (
                <LimitLine key={line.what} line={line} before={lastEdge / lasts} />
              ))}
              {/* Says and shows the values at one moment, for the mouse and for the arrow keys. */}
              {still ? null : (
                <input
                  type="range"
                  min={0}
                  max={last}
                  // Or Safari's Tab key skips it.
                  tabIndex={0}
                  // It would aim beside the mouse, by the width of its hidden thumb.
                  onMouseDown={(event) => {
                    event.preventDefault();
                  }}
                  defaultValue={0}
                  aria-label={label}
                  aria-valuetext={inWords(0)}
                  className="absolute inset-0 m-0 size-full cursor-default opacity-0"
                  onChange={({ currentTarget }) => {
                    look(Number(currentTarget.value));
                  }}
                  onBlur={() => {
                    look(null);
                  }}
                />
              )}
              <div
                data-cursor
                hidden
                className="pointer-events-none absolute inset-y-0 w-px bg-ink"
              />
              {children}
            </div>
            <div aria-hidden="true" className="relative h-6 pt-1.5 text-sm text-ink-muted">
              {QUARTERS.map((part) => (
                <span
                  key={part}
                  className="absolute -translate-x-1/2"
                  style={{ left: share(part, 1) }}
                >
                  {hour(start + lasts * part)}
                </span>
              ))}
            </div>
            {spans && spans.length > 0 ? (
              // Unless they are buttons, the list beside it says the same.
              <div aria-hidden={onSpan ? undefined : true} className="flex flex-col pt-1">
                {spans.map((span) => (
                  <SpanRow key={span.id} span={span} start={start} lasts={lasts} onSpan={onSpan} />
                ))}
              </div>
            ) : null}
          </div>
          {right.map((line) => (
            <Axis key={line.what} line={line} low={low} />
          ))}
        </div>
      </div>
      <figcaption
        aria-hidden="true"
        className={`flex min-h-5 flex-wrap gap-x-5 gap-y-1 text-sm text-ink-muted ${low ? "-order-1" : ""}`}
      >
        <span data-value className="order-last font-semibold text-ink tabular-nums" />
        {lines.map(({ what, name }) => (
          <span key={what} className="flex items-center gap-1.5">
            <span className={`h-0.75 w-4 rounded-full ${LOOKS[what].mark}`} />
            {name}
            <span data-value className="min-w-11 font-semibold text-ink tabular-nums" />
          </span>
        ))}
      </figcaption>
    </figure>
  );
}
