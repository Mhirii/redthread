import { amountText } from "../board/amounts";
import type { AnalysisResult } from "../generated/analysis/AnalysisResult";
import type { TimeSplit as Split } from "../generated/analysis/TimeSplit";
import { fill, text } from "../text/en";
import { boxLook } from "./box";
import { keyOf, namesIn } from "./readResult";

const words = text.results.split;

const PARTS = [
  { part: "connecting", colour: "bg-question" },
  { part: "waiting", colour: "bg-info" },
  { part: "receiving", colour: "bg-change" },
] as const;

const averageOf = ({ connecting, waiting, receiving }: Split) => connecting + waiting + receiving;
const time = (millis: number) => amountText({ type: "time", millis });

/** Whether to look at the connection, the server or the size of the answer. */
export function TimeSplit({ result }: { result: AnalysisResult }) {
  const { time_split: split } = result;
  if (split.length === 0) return null;
  const nameOf = namesIn(result);
  const longest = Math.max(1, ...split.map(averageOf));
  return (
    <section aria-labelledby="time-split" className={`flex flex-col gap-3 ${boxLook}`}>
      <h2 id="time-split" className="title text-xl">
        {words.title}
      </h2>
      <p className="text-sm text-ink-muted">{words.what}</p>
      {/* oxlint-disable-next-line jsx-a11y/no-redundant-roles -- without its dots, Safari takes it for no list */}
      <ul role="list" aria-label={words.title} className="flex flex-col gap-4 text-sm">
        {split.map((row) => (
          <li key={keyOf(row.of)} className="flex flex-col gap-1">
            <span className="flex flex-wrap justify-between gap-x-3">
              <span className="font-semibold wrap-anywhere">{nameOf(row.of)}</span>
              <span className="tabular-nums">
                {fill(words.average, { time: time(averageOf(row)) })}
              </span>
            </span>
            <span aria-hidden="true" className="flex h-3.5">
              {PARTS.map(({ part, colour }) => (
                <span
                  key={part}
                  className={colour}
                  style={{ width: `${((row[part] / longest) * 100).toFixed(2)}%` }}
                />
              ))}
            </span>
            <span className="flex flex-wrap gap-x-4 text-ink-muted tabular-nums">
              {PARTS.map(({ part, colour }) => (
                <span key={part} className="flex items-center gap-1.5">
                  <span aria-hidden="true" className={`size-3 rounded-s ${colour}`} />
                  {fill(words[part], { time: time(row[part]) })}
                </span>
              ))}
            </span>
          </li>
        ))}
      </ul>
      <p className="text-sm text-ink-muted">{words.against}</p>
    </section>
  );
}
