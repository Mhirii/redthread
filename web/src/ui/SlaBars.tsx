import type { Action } from "../api/results";
import { amountText } from "../board/amounts";
import type { Slas } from "../generated/analysis/Slas";
import { fill, text } from "../text/en";
import { amount } from "../text/size";
import { Bars } from "./Bars";
import { against } from "./measured";

const words = text.results.sla;
const time = (millis: number) => amountText({ type: "time", millis });
const percent = (share: number) => amountText({ type: "share", ratio: share * 1_000_000 });
/** Both in seconds, so that they can be compared at a glance. */
const seconds = (millis: number, digits: number) => amount(Number((millis / 1000).toFixed(digits)));
function inSeconds(value: number, limit: number) {
  const same = seconds(value, 1) === seconds(limit, 1) && value !== limit;
  const digits = same ? 2 : 1;
  return fill(words.of, { value: seconds(value, digits), limit: seconds(limit, digits) });
}

/** The p90 of each action, and whether it is over a limit. */
export function SlaBars({ actions, sla }: { actions: readonly Action[]; sla: Slas }) {
  const longest = Math.max(1, ...actions.map(({ p90 }) => p90));
  return (
    <Bars
      label={words.actions}
      overWords={words.over}
      bars={actions.map((action) => {
        const { limits, broken, over } = against(action, sla);
        // The bar shows the p90, so another broken limit is said beside the name.
        const others = [
          action.name,
          ...(broken.includes("average")
            ? [fill(words.brokenAverage, { average: time(action.average) })]
            : []),
          ...(broken.includes("failed")
            ? [fill(words.brokenFailed, { failed: percent(action.failed) })]
            : []),
        ];
        return {
          id: action.name,
          name: broken.includes("p90") ? action.name : others.join(", "),
          value: limits.p90 === null ? time(action.p90) : inSeconds(action.p90, limits.p90),
          share: action.p90 / longest,
          over,
        };
      })}
    />
  );
}
