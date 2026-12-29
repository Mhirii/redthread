import type { AnalysisResult } from "../generated/analysis/AnalysisResult";
import { fill, text } from "../text/en";
import { boxLook } from "./box";
import { type IncidentLook, incidentsOf } from "./incident";
import { type ChartSpan, NumberMark } from "./RunChart";
import { timeOf } from "./readResult";
import { ShortList } from "./ShortList";

const words = text.results.incidents;
/** Under the chart. More would push the list out of sight. */
const BARS = 6;
const ROWS = 10;

/** The bars under the chart, and the line for those that have no room. */
export function barsOf(result: AnalysisResult): { spans: ChartSpan[]; more: string | null } {
  const { start, end } = timeOf(result);
  const all = incidentsOf(result);
  const spans = all.slice(0, BARS).map(({ id, number, title, tone, window }) => ({
    id,
    number,
    name: title,
    tone,
    from: Math.max(0, window.start - start),
    to: Math.min(end, window.end) - start,
  }));
  const more = all.length - spans.length;
  return { spans, more: more > 0 ? fill(words.more, { count: String(more) }) : null };
}

type Props = {
  result: AnalysisResult;
  /** The one whose time stands out in the chart. */
  marked: string | null;
  onMark: (incident: IncidentLook | null) => void;
};

/** What went wrong and when, the most important first. */
export function Incidents({ result, marked, onMark }: Props) {
  if (!result.judged) return null;
  const incidents = incidentsOf(result);
  return (
    <section aria-labelledby="incidents" className={`flex flex-col gap-2 ${boxLook}`}>
      <h2 id="incidents" className="title text-xl">
        {words.title}
      </h2>
      {incidents.length === 0 ? <p>{words.none}</p> : null}
      <ShortList label={words.title} rows={incidents} step={ROWS}>
        {(one) => (
          <li
            key={one.id}
            // For when more are shown.
            tabIndex={-1}
            className={`flex items-center gap-3 border-t border-border-soft px-2 py-2 ${marked === one.id ? "bg-surface-selected text-on-selected" : ""}`}
            onPointerEnter={() => {
              onMark(one);
            }}
            onPointerLeave={() => {
              onMark(null);
            }}
          >
            <NumberMark number={one.number} tone={one.tone} />
            <div className="min-w-0 flex-1">
              <button
                type="button"
                title={words.mark}
                className="cursor-pointer rounded-s text-left font-semibold wrap-anywhere"
                onFocus={() => {
                  onMark(one);
                }}
                onBlur={() => {
                  onMark(null);
                }}
                onClick={() => {
                  onMark(one);
                }}
              >
                {one.title}
              </button>
              <p className={`text-sm wrap-anywhere ${marked === one.id ? "" : "text-ink-muted"}`}>
                {one.detail}
              </p>
            </div>
            <div className="flex-none text-right">
              <p className="title text-xl">{one.worst}</p>
              <p className={`text-sm ${marked === one.id ? "" : "text-ink-muted"}`}>
                {one.measure}
              </p>
            </div>
          </li>
        )}
      </ShortList>
    </section>
  );
}
