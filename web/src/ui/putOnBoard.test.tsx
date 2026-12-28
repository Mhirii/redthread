import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import type { ComponentProps } from "react";
import { renderToStaticMarkup } from "react-dom/server";
import { expect, test } from "vitest";

import { fill, text } from "../text/en";
import { PutOnBoard } from "./PutOnBoard";

const words = text.results.put;
type Props = ComponentProps<typeof PutOnBoard>;

function render(state: Partial<Props>) {
  const markup = renderToStaticMarkup(
    <QueryClientProvider client={new QueryClient()}>
      <PutOnBoard
        analysis="done"
        limits
        undecided={null}
        script={false}
        put={async () => Promise.resolve({ cards: 0 })}
        onDone={() => {}}
        {...state}
      />
    </QueryClientProvider>,
  );
  return { line: /<p[^>]*>(.*?)<\/p>/.exec(markup)?.[1], off: / disabled=""/.test(markup) };
}

test("once nothing is missing, the button works and says that existing cards stay", () => {
  expect(render({})).toEqual({ line: words.ready, off: false });
});

test.each<[string, Partial<Props>, string]>([
  ["which script is the main one", { script: true, analysis: "running" }, words.script],
  ["a file", { undecided: "old.jtl", limits: false }, fill(words.decide, { name: "old.jtl" })],
  ["results", { analysis: "missing", limits: false }, words.missing],
  ["a failed analysis", { analysis: "failed", limits: false }, words.failed],
  ["the limits", { analysis: "running", limits: false }, words.sla],
  ["the analysis", { analysis: "running" }, words.running],
])("the button waits for %s, and says so", (_, state, line) => {
  expect(render(state)).toEqual({ line, off: true });
});
