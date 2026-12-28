/* The eight drawings of a file, in units of 288 by 152. They show what was read, and nothing else. */

import type { Drawing as Shown } from "../api/evidence";
import type { Stroke } from "../generated/board/Stroke";
import { fill, LOCALE, text } from "../text/en";
import { DRAWING } from "../theme/sizes";
import { strokePath } from "./Sketch";

const words = text.board.panel.drawing;
const { width: WIDTH, height: HEIGHT } = DRAWING;

const number = new Intl.NumberFormat(LOCALE, { maximumFractionDigits: 1 });
/** "50%" and "1.2 s". */
const withUnit = (value: number, unit: string) =>
  `${number.format(value)}${unit && unit !== "%" ? ` ${unit}` : unit}`;

/** A drawing has no room for more, and can't cut a line by itself. */
const cut = (line: string, most: number) =>
  line.length > most ? `${line.slice(0, most - 1).trimEnd()}…` : line;

/** The name of a request differs at its end, so what goes is in the middle. */
const cutName = (name: string, most: number) =>
  name.length > most ? `${name.slice(0, 5)}…${name.slice(name.length - most + 6)}` : name;

/** Whether a name is too long for the usual column. */
const isLong = (rows: readonly { name: string }[], most: number) =>
  rows.some(({ name }) => name.length > most);

/** How many lines, bars or steps fit. */
const MOST = { curve: Infinity, log: 6, code: 6, trace: 4, values: 4, bars: 4, heat: 6, plan: 5 };

/** The ones around the first that is red. */
function fitting<T extends { red?: boolean }>(rows: readonly T[], most: number): T[] {
  const first = Math.max(
    0,
    rows.findIndex(({ red }) => red),
  );
  const start = Math.max(0, Math.min(first - 1, rows.length - most));
  return rows.slice(start, start + most);
}

const rowsOf = (drawing: Shown): readonly unknown[] => {
  switch (drawing.kind) {
    case "curve":
      return [];
    case "log":
    case "code":
      return drawing.lines;
    case "values":
    case "heat":
      return drawing.rows;
    case "bars":
      return drawing.bars;
    default:
      return drawing.steps;
  }
};

/** How many it has that aren't drawn. */
export const leftOut = (drawing: Shown) => Math.max(0, rowsOf(drawing).length - MOST[drawing.kind]);

/** A round number that is about this large. */
function rounded(value: number): number {
  const power = 10 ** Math.floor(Math.log10(value));
  return ([1, 2, 2.5, 5, 10].find((step) => step * power >= value) ?? 10) * power;
}

type Of<K extends Shown["kind"]> = Extract<Shown, { kind: K }>;

function Curve({ points, limit, unit }: Of<"curve">) {
  const [left, right, bottom, top] = [40, 278, 126, 14];
  const most = Math.max(...points.map(([, value]) => value), limit ?? 0, Number.EPSILON);
  // Half full has to look half full.
  const whole = unit === "%" && most <= 100;
  const step = limit ? limit / 2 : whole ? 50 : rounded(most / 2);
  const ticks = [0, step, step * 2];
  const highest = whole ? 100 : Math.max(most, step * 2) * (limit ? 1.12 : 1);
  const start = points[0]?.[0] ?? 0;
  const span = (points.at(-1)?.[0] ?? start) - start || 1;
  const y = (value: number) => (bottom - (value / highest) * (bottom - top)).toFixed(1);
  const x = (time: number) => (left + ((time - start) / span) * (right - left)).toFixed(1);
  const line = points.map(([time, value]) => `${x(time)} ${y(value)}`).join("L");
  return (
    <>
      {ticks.map((tick) => {
        const isLimit = tick === limit;
        return (
          <g key={tick}>
            <path d={`M${left} ${y(tick)}H${right}`} className={isLimit ? "limit" : "rule"} />
            <text
              x={left - 5}
              y={Number(y(tick)) + 4}
              textAnchor="end"
              className={isLimit ? "small bold" : "small quiet"}
            >
              {number.format(tick)}
              {unit === "%" ? unit : ""}
            </text>
          </g>
        );
      })}
      {unit === "%" ? null : (
        <text x={left} y="10" className="small quiet">
          {unit}
        </text>
      )}
      <path d={`M${line}V${bottom}H${left}Z`} className="area" />
      <path d={`M${line}`} className="line" />
      <text x={left} y={HEIGHT - 8} className="small quiet">
        {words.start}
      </text>
      <text x={right} y={HEIGHT - 8} textAnchor="end" className="small quiet">
        {words.end}
      </text>
    </>
  );
}

const inkOf = (red: boolean | undefined) => (red ? "wrong" : "");

type Line = { mark: string; words: string; red: boolean };

function Lines({ rows, look, from }: { rows: Line[]; look: string; from: number }) {
  return rows.map(({ mark, words: said, red }, index) => {
    const y = 20 + index * 24;
    // A line without a time starts where the times do.
    const x = mark || look === "added" ? from : 10;
    return (
      // oxlint-disable-next-line react/no-array-index-key -- two lines of a file can be the same
      <g key={index}>
        {red ? (
          <rect x="4" y={y - 16} width={WIDTH - 8} height="22" rx="3" className="wrong-row" />
        ) : null}
        <text x="10" y={y} className={look}>
          {mark}
        </text>
        <text x={x} y={y} className={inkOf(red)}>
          {cut(said, Math.floor((WIDTH - x) / 6.4))}
        </text>
      </g>
    );
  });
}

function Log({ lines }: Of<"log">) {
  const rows = fitting(lines, MOST.log).map(({ at, words: said, red }) => ({
    mark: at,
    words: said,
    red,
  }));
  return <Lines rows={rows} look="quiet" from={68} />;
}

function Code({ lines }: Of<"code">) {
  const rows = fitting(lines, MOST.code).map(({ added, words: said, red }) => ({
    mark: added ? "+" : "",
    words: said,
    red,
  }));
  return <Lines rows={rows} look="added" from={28} />;
}

const oneSecond = 1000;
const lengthText = (millis: number) =>
  millis < oneSecond
    ? withUnit(millis, words.milliseconds)
    : withUnit(millis / oneSecond, words.seconds);

function Trace({ steps }: Of<"trace">) {
  const [left, room] = [108, 132];
  const end = Math.max(...steps.map(({ start, length }) => start + length), 1);
  return fitting(steps, MOST.trace).map(({ name, start, length, red }, index) => {
    const y = 14 + index * 32;
    const x = left + (start / end) * room;
    const width = Math.max(3, (length / end) * room);
    return (
      // oxlint-disable-next-line react/no-array-index-key -- the same step can come twice
      <g key={index}>
        <text x="8" y={y + 12}>
          {cut(name, 16)}
        </text>
        <rect x={x} y={y} width={width} height="16" rx="3" className={red ? "bar-wrong" : "bar"} />
        <text x={x + width + 5} y={y + 12} className="small quiet">
          {lengthText(length)}
        </text>
      </g>
    );
  });
}

function Values({ rows }: Of<"values">) {
  const shown = fitting(rows, MOST.values);
  const each = Math.min(42, (HEIGHT - 12) / shown.length);
  return shown.map(({ name, value, red }, index) => {
    const y = 34 + index * each;
    return (
      <g key={name}>
        {index > 0 ? <path d={`M12 ${y - 24}H276`} className="rule" /> : null}
        <text x="12" y={y} className="quiet">
          {cut(name, 24)}
        </text>
        <text x="276" y={y + 2} textAnchor="end" className={`large ${inkOf(red)}`}>
          {cut(value, 14)}
        </text>
      </g>
    );
  });
}

function BarRows({ bars, unit }: Of<"bars">) {
  const most = Math.max(...bars.map(({ value }) => value), Number.EPSILON);
  const shown = fitting(bars, MOST.bars);
  const each = Math.min(42, (HEIGHT - 10) / shown.length);
  const [left, room, letters] = isLong(shown, 11) ? [126, 88, 16] : [82, 136, 11];
  return shown.map(({ name, value, red }, index) => {
    const y = 14 + index * each;
    const width = Math.max(2, (value / most) * room);
    return (
      <g key={name}>
        <text x="12" y={y + 17}>
          {cutName(name, letters)}
        </text>
        <rect
          x={left}
          y={y}
          width={width}
          height="26"
          rx="3"
          className={red ? "bar-symptom" : "bar-plain"}
        />
        <text x={left + 6 + width} y={y + 18} className="bold">
          {withUnit(value, unit)}
        </text>
      </g>
    );
  });
}

function Heat({ columns, rows }: Of<"heat">) {
  const shown = rows.slice(0, MOST.heat);
  const [left, right, letters] = isLong(shown, 10) ? [104, 280, 15] : [64, 280, 10];
  const width = (right - left) / Math.max(1, columns.length);
  const height = 116 / Math.max(1, shown.length);
  return (
    <>
      {shown.map(({ name, shares }, row) => (
        <g key={name}>
          <text
            x={left - 6}
            y={10 + (row + 0.5) * height + 4}
            textAnchor="end"
            className="small quiet"
          >
            {cutName(name, letters)}
          </text>
          {shares.map((share, column) => (
            <rect
              key={columns[column]}
              x={left + column * width}
              y={10 + row * height}
              width={width - Math.min(1.6, width * 0.2)}
              height={height - 2}
              rx="2"
              opacity={Math.max(0.07, share).toFixed(2)}
              className="bar-symptom"
            />
          ))}
        </g>
      ))}
      <text x={left} y={HEIGHT - 8} className="small quiet">
        {columns[0]}
      </text>
      <text x={right} y={HEIGHT - 8} textAnchor="end" className="small quiet">
        {columns.at(-1)}
      </text>
    </>
  );
}

/** A tree: each step stands below the one that asked for it. */
function Plan({ steps }: Of<"plan">) {
  const shown = steps.slice(0, MOST.plan);
  const depths = Math.max(...shown.map(({ depth }) => depth), 0);
  const down = depths > 0 ? Math.min(58, (HEIGHT - 54) / depths) : 0;
  const tall = Math.min(38, down ? down - 10 : 38);
  const boxes = shown.map((step, index) => {
    const beside = shown.filter(({ depth }) => depth === step.depth);
    const width = Math.min(150, (WIDTH - 12 - (beside.length - 1) * 10) / beside.length);
    const place = shown.slice(0, index).filter(({ depth }) => depth === step.depth).length;
    const all = beside.length * width + (beside.length - 1) * 10;
    const x = (WIDTH - all) / 2 + place * (width + 10);
    return { step, index, width, x, y: 14 + step.depth * down };
  });
  return boxes.map(({ step, index, x, y, width }) => {
    const { depth, name, what, red } = step;
    const parent = boxes.slice(0, index).findLast((box) => box.step.depth === depth - 1);
    const letters = Math.floor((width - 16) / 6);
    return (
      <g key={index}>
        {parent ? (
          <path
            d={`M${parent.x + parent.width / 2} ${parent.y + tall}V${y - 5}H${x + width / 2}V${y}`}
            className="branch"
          />
        ) : null}
        <rect
          x={x}
          y={y}
          width={width}
          height={tall}
          rx="5"
          className={red ? "step-wrong" : "step"}
        />
        <text x={x + 10} y={y + 16} className="bold">
          {cut(name, letters)}
        </text>
        {tall > 30 ? (
          <text x={x + 10} y={y + 30} className={red ? "small wrong" : "small quiet"}>
            {cut(what, letters)}
          </text>
        ) : null}
      </g>
    );
  });
}

function Inside({ drawing }: { drawing: Shown }) {
  switch (drawing.kind) {
    case "curve":
      return <Curve {...drawing} />;
    case "log":
      return <Log {...drawing} />;
    case "code":
      return <Code {...drawing} />;
    case "trace":
      return <Trace {...drawing} />;
    case "values":
      return <Values {...drawing} />;
    case "bars":
      return <BarRows {...drawing} />;
    case "heat":
      return <Heat {...drawing} />;
    default:
      return <Plan {...drawing} />;
  }
}

/** What a screen reader says instead. */
export function sentenceFor(name: string, drawing: Shown): string {
  const rows = (each: [string, string][]) =>
    fill(words.rows, {
      name,
      rows: each.map(([row, value]) => fill(words.row, { name: row, value }).trim()).join(", "),
    });
  switch (drawing.kind) {
    case "curve": {
      const { points, limit, unit } = drawing;
      const most = withUnit(Math.max(...points.map(([, value]) => value)), unit);
      const last = withUnit(points.at(-1)?.[1] ?? 0, unit);
      if (limit === null) return fill(words.curve, { name, most, last });
      return fill(words.curveLimit, { name, most, last, limit: withUnit(limit, unit) });
    }
    case "log":
      return rows(drawing.lines.map(({ at, words: said }) => [at, said]));
    case "code":
      return rows(drawing.lines.map(({ added, words: said }) => [added ? "+" : "", said]));
    case "trace":
      return rows(drawing.steps.map((step) => [step.name, lengthText(step.length)]));
    case "values":
      return rows(drawing.rows.map((row) => [row.name, row.value]));
    case "bars":
      return rows(drawing.bars.map((bar) => [bar.name, withUnit(bar.value, drawing.unit)]));
    case "heat": {
      const cells = drawing.rows.flatMap(({ name: row, shares }) =>
        shares.map((share, column) => ({ row, share, column: drawing.columns[column] ?? "" })),
      );
      const highest = Math.max(...cells.map(({ share }) => share));
      const { row, column } = cells.find(({ share }) => share === highest) ?? {
        row: "",
        column: "",
      };
      const [first = "", last = ""] = [drawing.columns[0], drawing.columns.at(-1)];
      return fill(words.heat, { name, first, last, row, column });
    }
    default:
      return rows(drawing.steps.map((step) => [step.name, step.what]));
  }
}

type Props = { name: string; drawing: Shown; strokes?: readonly Stroke[] };

export function Drawing({ name, drawing, strokes }: Props) {
  return (
    <svg
      role="img"
      aria-label={sentenceFor(name, drawing)}
      viewBox={`0 0 ${WIDTH} ${HEIGHT}`}
      className="drawing"
    >
      <Inside drawing={drawing} />
      {strokes?.map((stroke, index) => (
        <path
          // oxlint-disable-next-line react/no-array-index-key -- drawn once, and never moved
          key={index}
          d={strokePath(stroke)}
          className="stroke"
        />
      ))}
    </svg>
  );
}
