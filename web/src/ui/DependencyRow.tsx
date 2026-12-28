import { api } from "../api";
import type { CheckedDependency } from "../generated/script/CheckedDependency";
import { fill, text } from "../text/en";
import { amount } from "../text/size";
import { Button } from "./Button";
import { ListRow } from "./List";
import { ErrorNotice } from "./Notice";
import { useScript } from "./ScriptContext";
import { Sentence } from "./Sentence";
import { StepLink } from "./StepLink";
import { useCorrect } from "./useCorrect";

const words = text.parsed.dependency;

/** How it is known, and what the results say. */
function why({ dependency, counts, check }: CheckedDependency): string {
  const { provenance } = dependency;
  const known = typeof provenance === "object" ? words.known.ai : words.known[provenance];
  const { runs, failed } = counts.after_failure;
  const seen = fill(words.checks[check], { runs: amount(runs), failed: amount(failed) });
  return `${known} ${seen}`;
}

/** One step that needs a value from another, and whether that is real. */
export function DependencyRow({ one }: { one: CheckedDependency }) {
  const { run } = useScript();
  const correct = useCorrect();
  const { id, from, to, variable } = one.dependency;
  const say = (name: string, holds: boolean | null) => (
    <Button
      size="s"
      working={correct.isWorking}
      onClick={() => {
        correct.mutate(async () => api.answerDependency(run, { dependency: id, holds }));
      }}
    >
      {name}
    </Button>
  );
  const canSay = one.said === null && (one.guess || one.check === "contradicted");
  const hasAnswer = one.said !== null;
  return (
    <ListRow
      title={
        <span className="font-normal">
          <Sentence
            line={words.line}
            parts={{
              from: <StepLink id={from} />,
              to: <StepLink id={to} />,
              variable: <code>{variable}</code>,
            }}
          />
        </span>
      }
      detail={
        one.said === null ? why(one) : `${words.said[one.said ? "real" : "wrong"]} ${why(one)}`
      }
      past={one.said === false}
      below={
        canSay || hasAnswer || correct.error ? (
          <div className="flex flex-col gap-2">
            {canSay || hasAnswer ? (
              <div className="flex flex-wrap gap-2">
                {canSay ? say(words.real, true) : null}
                {canSay ? say(words.wrong, false) : null}
                {hasAnswer ? say(text.parsed.takeBack, null) : null}
              </div>
            ) : null}
            <ErrorNotice error={correct.error} />
          </div>
        ) : null
      }
    />
  );
}
