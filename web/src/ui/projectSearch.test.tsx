import { renderToStaticMarkup } from "react-dom/server";
import { expect, test, vi } from "vitest";

import type { SearchResult } from "../generated/SearchResult";
import { text } from "../text/en";
import { SearchResults } from "./ProjectSearch";

// A link needs the whole router, and only where it goes counts here.
vi.mock("./RowLink", () => ({
  RowLink: ({ children, ...where }: { children: string }) => (
    <span data-where={JSON.stringify(where)}>{children}</span>
  ),
}));

const card = {
  id: "c1",
  title: "The connection pool is full",
  kind: "hypothesis",
  campaign: "k1",
  campaign_name: "Release 2.4",
  line: [
    { text: "All 50 connections of Hikari", is_word: false },
    { text: "Pool", is_word: true },
  ],
} as const;
const file = {
  id: "f1",
  name: "db-metrics.csv",
  kind: "metrics",
  run: "r3",
  run_number: 3,
  run_name: "Stress",
  campaign_name: "Release 2.4",
  line: [],
} as const;

const show = (found: Partial<SearchResult>) =>
  renderToStaticMarkup(<SearchResults found={{ cards: [], files: [], more: false, ...found }} />)
    .replaceAll("&quot;", '"')
    .replaceAll("&amp;", "&");

test("each result says where it is, marks the words and opens its page", () => {
  const script = { ...file, id: "f2", name: "shop.jmx", kind: "jmx", run_name: null } as const;
  const markup = show({
    cards: [{ ...card, line: [...card.line] }],
    files: [
      { ...file, line: [] },
      { ...script, line: [] },
    ],
  });
  expect(markup).toContain("Hypothesis, Release 2.4");
  expect(markup).toMatch(/of Hikari<mark[^>]*>Pool<\/mark>/u);
  expect(markup).toContain("Metrics, Release 2.4, Stress");
  expect(markup).toContain("Script, Release 2.4, Run 3");
  const links = [...markup.matchAll(/data-where="(\{.*?\})">/gu)].map(([, where = ""]) =>
    JSON.parse(where),
  );
  expect(links).toEqual([
    { to: "/campaigns/$campaign/board", params: { campaign: "k1" }, search: { card: "c1" } },
    { to: "/runs/$run", params: { run: "r3" } },
    { to: "/runs/$run/script", params: { run: "r3" } },
  ]);
  expect(markup).not.toContain(text.search.more);
});

test("it says when there is nothing, and when there is more", () => {
  expect(show({})).toContain(text.search.nothing);
  expect(show({ files: [{ ...file, line: [] }], more: true })).toContain(text.search.more);
});
