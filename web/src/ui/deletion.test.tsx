import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { renderToStaticMarkup } from "react-dom/server";
import { expect, test } from "vitest";

import { ApiFailure } from "../api/client";
import { obliterationAsks } from "../api/queries";
import { PROGRESS_ASKS } from "../theme/times";
import { BanishedProjects } from "./BanishedProjects";
import { lastWords, whatGoes, whatIsLeft } from "./ObliterateDialog";

test("the dialog says what goes, with one of a thing too", () => {
  expect(whatGoes({ runs: 12, cards: 214, bytes: 8_300_000_000 })).toBe(
    "This permanently deletes 12 runs, 214 cards and 8.3 GB of files. It can't be undone. Backups keep a copy until they expire.",
  );
  expect(whatGoes({ runs: 1, cards: 1, bytes: 0 })).toContain("1 run, 1 card and 0 bytes of files");
});

test("every one of the four lines can come, and names the project", () => {
  const lines = [0, 0.25, 0.5, 0.999].map((chance) => lastWords("Checkout Q3", chance));
  expect(new Set(lines).size).toBe(4);
  for (const line of lines) expect(line).toContain('"Checkout Q3"');
});

test("a failure says what is left, or that nobody knows", () => {
  expect(whatIsLeft({ files: 1, rows: 1_200 })).toBe(
    "The project stays hidden and we will try again. Details: 1 file and 1,200 database entries are left.",
  );
  expect(whatIsLeft(null)).toContain("what is left isn't known yet.");
});

test("it is asked again until it ends, also after a break in the network", () => {
  expect(obliterationAsks(undefined, null)).toBe(PROGRESS_ASKS);
  expect(obliterationAsks({ state: "running", left: null }, null)).toBe(PROGRESS_ASKS);
  expect(obliterationAsks(undefined, new ApiFailure("unreachable"))).toBe(PROGRESS_ASKS);
  expect(obliterationAsks({ state: "done", left: null }, null)).toBe(false);
  expect(obliterationAsks({ state: "failed", left: null }, null)).toBe(false);
  expect(obliterationAsks(undefined, new ApiFailure("not_found"))).toBe(false);
});

const list = (days: number[]) =>
  renderToStaticMarkup(
    <QueryClientProvider client={new QueryClient()}>
      <BanishedProjects
        projects={days.map((days_left) => ({
          id: `${days_left}`,
          name: `Shop ${days_left}`,
          workspace: null,
          days_left,
        }))}
      />
    </QueryClientProvider>,
  );

test("the banished projects have their days, and without any there is no list", () => {
  expect(list([1, 30])).toMatch(/1 day left\..*30 days left\./);
  expect(list([1])).toContain('aria-label="Bring back Shop 1"');
  expect(list([])).toBe("");
});
