import type { RunAnalysis } from "../generated/RunAnalysis";
import { text } from "../text/en";
import { boxLook } from "./box";
import { Notice } from "./Notice";
import { Busy } from "./Progress";

const words = text.results.state;

type Props = {
  analysis: RunAnalysis;
  /** Someone confirmed the limits of the campaign. */
  hasLimits: boolean;
  /** It can't start before someone says which script the test ran. */
  waitsForScript: boolean;
  /** Some file with results is in use. */
  hasResults: boolean;
};

function Now({ analysis: { state, result }, hasLimits, waitsForScript, hasResults }: Props) {
  if (state === "waiting" || state === "reading") {
    if (waitsForScript) {
      return (
        <Notice tone="news" title={words.waitsForScript}>
          {result ? words.before : null}
        </Notice>
      );
    }
    return (
      <div className={boxLook}>
        <Busy>{result ? words.again : words.working}</Busy>
      </div>
    );
  }
  if (state === "refused") {
    return <Notice tone="look" title={hasResults ? words.refused : words.noResults} />;
  }
  if (state === "failed") {
    return (
      <Notice tone="look" title={words.failed}>
        {result ? words.before : null}
      </Notice>
    );
  }
  // Without a script, limits wouldn't give a verdict either.
  if (!result || result.grouped_by === "label" || hasLimits) return null;
  return (
    <Notice tone="look" title={words.noLimits}>
      {words.noLimitsWhy}
    </Notice>
  );
}

/** How far the analysis of a run is, and what it still needs. */
export function AnalysisState(props: Props) {
  const { state, result } = props.analysis;
  return (
    <>
      <Now {...props} />
      {/* Also while something else is going on, or it would look as if every limit held. */}
      {result?.grouped_by === "label" ? (
        <Notice tone="look" title={words.noScript}>
          {words.noScriptWhy}
        </Notice>
      ) : null}
      {/* The numbers come without a reload, so a screen reader has to be told. */}
      <p aria-live="polite" className="sr-only">
        {state === "read" ? words.done : null}
      </p>
    </>
  );
}
