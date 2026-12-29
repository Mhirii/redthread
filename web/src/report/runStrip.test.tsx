import { renderToStaticMarkup } from "react-dom/server";
import { expect, test } from "vitest";

import type { RunReport } from "../api/report";
import { fill, text } from "../text/en";
import { RunStrip } from "./RunStrip";

const words = text.report.strip;
const run = (id: string, over: number | null): RunReport => ({
  id,
  name: `Run ${id}`,
  start: 0,
  lasts: 0,
  load: "",
  over,
  leftOut: null,
  gaps: [],
  views: [],
});

test("each run says how many are over, and one without limits or a verdict says only that", () => {
  const unjudged = { ...run("4", null), cannotBeJudged: true };
  const strip = renderToStaticMarkup(
    <RunStrip runs={[run("1", null), run("2", 0), run("3", 4), unjudged]} />,
  );
  const [, first = "", second = "", third = "", fourth = ""] = strip.split("<li");
  expect(first).toContain(words.noLimits);
  expect(second).toContain(words.none);
  expect(third).toContain(fill(words.over, { count: "4" }));
  expect(fourth).toContain(words.notJudged.replace("'", "&#x27;"));
});
