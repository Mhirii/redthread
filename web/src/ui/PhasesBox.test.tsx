import { renderToStaticMarkup } from "react-dom/server";
import { expect, test } from "vitest";

import { stressResult } from "../../gallery/madeResult";
import type { SampleKind } from "../generated/analysis/SampleKind";
import { text } from "../text/en";
import { WholeTest } from "./PhasesBox";

test("the curve of the failures says what it counts", () => {
  const { main } = stressResult;
  if (!main) throw new Error("The made-up run has a chart");
  const totals = { samples: 1, failures: 1, average: 1, p90: 1, p95: 1, p99: 1 };
  const drawn = (kind: SampleKind) => {
    const rows = [{ of: main.of, kind, totals, broke: [] }];
    const points = main.points.map(({ at }) => ({
      at,
      users: 1,
      average: 1,
      samples: 1,
      failures: 1,
    }));
    const result = {
      ...stressResult,
      scenarios: [{ name: null, actions: 1, share: null, points, all: null, rows }],
    };
    return renderToStaticMarkup(<WholeTest result={result} main={main} />);
  };
  expect(drawn("user_action")).toContain(text.results.phases.failedActions);
  expect(drawn("request")).toContain(text.results.phases.failures);
  expect(drawn("request")).not.toContain(text.results.phases.failedActions);
});
