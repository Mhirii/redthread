import type { AnalysisResult } from "../generated/analysis/AnalysisResult";
import type { Compared } from "../generated/analysis/Compared";
import type { Difference } from "../generated/analysis/Difference";
import { fill, text } from "../text/en";
import { amount } from "../text/size";
import { freeText } from "./against";
import { boxLook } from "./box";
import { ListRow } from "./List";
import { keyOf, namesIn, phaseNames } from "./readResult";
import { ShortList } from "./ShortList";

const words = text.results.against;

function verdictOf({ measure, is_better: isBetter }: Difference): string {
  if (measure === "errors") return isBetter ? words.fewerErrors : words.moreErrors;
  return isBetter ? words.faster : words.slower;
}

function detailOf(one: Difference): string {
  const { measure, now, before, moved_alone: alone } = one;
  const line = fill(measure === "errors" ? words.errors : words.median, {
    now: freeText(now),
    before: freeText(before),
  });
  // Results that an older version stored don't have it.
  if (typeof alone !== "number") return line;
  return `${line}. ${fill(words.mayNotBeReal, { percent: amount(alone) })}`;
}

/** What makes the comparison weaker, one line for each. */
function doubts({ same_scripts: sameScripts, same_load: sameLoad, comparison }: Compared) {
  const { users, baseline_users: before } = comparison;
  const load = fill(words.otherLoad, { users: amount(users), before: amount(before) });
  return [...(sameScripts ? [] : [words.otherScripts]), ...(sameLoad ? [] : [load])];
}

type Props = {
  result: AnalysisResult;
  compared: Compared;
  /** The name of the baseline. Null until it is known. */
  baseline: string | null;
};

/** What got better or worse since the baseline. The server decides what is a difference. */
export function AgainstBaseline({ result, compared, baseline }: Props) {
  const { compared: enough, elements, phases: enoughIn, differences, noise } = compared.comparison;
  // Results that an older version stored don't have it.
  const whole = compared.comparison.as_a_whole ?? null;
  const nameOf = namesIn(result);
  // Two climbs only differ by their users.
  const phases = phaseNames(result.phases).map(({ long }) => long);
  const leftOut = phases.filter((_, at) => !enoughIn.includes(at));
  return (
    <section aria-labelledby="against" className={`flex flex-col gap-2 ${boxLook}`}>
      <h2 id="against" className="title text-xl">
        {words.title}
      </h2>
      {baseline === null ? null : (
        <p className="wrap-anywhere">{fill(words.baseline, { run: baseline })}</p>
      )}
      {doubts(compared).map((line) => (
        <p key={line}>{line}</p>
      ))}
      <p className="text-sm text-ink-muted">
        {enough > 0
          ? fill(words.enough, { compared: amount(enough), all: amount(elements) })
          : words.none}
      </p>
      {enough > 0 && leftOut.length > 0 ? (
        <p className="text-sm text-ink-muted">
          {fill(words.leftOut, { phases: leftOut.join("; ") })}
        </p>
      ) : null}
      {whole ? <p>{words.asAWhole[whole]}</p> : null}
      {enough > 0 && typeof noise === "number" ? (
        <p className="text-sm text-ink-muted">{fill(words.noise, { percent: amount(noise) })}</p>
      ) : null}
      {differences.length > 0 ? (
        <ShortList label={words.title} rows={differences}>
          {(one) => (
            <ListRow
              key={`${one.phase} ${one.now.type} ${keyOf(one.of)}`}
              title={fill(words.place, {
                action: nameOf(one.of),
                phase: phases[one.phase] ?? "",
              })}
              detail={detailOf(one)}
              end={
                <span className={`font-semibold ${one.is_better ? "text-good" : "text-symptom"}`}>
                  {verdictOf(one)}
                </span>
              }
            />
          )}
        </ShortList>
      ) : null}
      {differences.length === 0 && enough > 0 ? <p>{words.same}</p> : null}
    </section>
  );
}
