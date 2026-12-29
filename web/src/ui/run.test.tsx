import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import {
  createMemoryHistory,
  createRootRoute,
  createRouter,
  RouterContextProvider,
} from "@tanstack/react-router";
import { renderToStaticMarkup } from "react-dom/server";
import { expect, test } from "vitest";

import { asItComes } from "../api/forms";
import type { ReadOutcome } from "../generated/reading/ReadOutcome";
import type { Refusal } from "../generated/reading/Refusal";
import type { RunFile } from "../generated/RunFile";
import { fill, text } from "../text/en";
import { whyRefused } from "../text/refusal";
import { aboutLoad } from "../text/script";
import { size } from "../text/size";
import { guessRun } from "./guessRun";
import { RunFileRow } from "./RunFileRow";
import { ScriptFindings } from "./ScriptFindings";

const file = (more: Partial<RunFile>): RunFile => ({
  id: "f",
  run: "r",
  name: "stress-2.jtl",
  kind: "jtl",
  size: 1_000,
  injector: null,
  state: "read",
  part_size: 8_388_608,
  missing: [],
  bytes_read: 0,
  settings: asItComes,
  left_out: false,
  main_script: false,
  outcome: null,
  ...more,
});

const read: ReadOutcome = {
  kind: "jtl",
  rows: 1_607_440,
  nested: 0,
  broken: 3,
  broken_lines: [4, 9, 12],
  cut_off: true,
  missing: [{ column: "Latency", setting: "x" }],
  layout: { kind: "csv", delimiter: ";", header: true },
  packing: "none",
  encoding: "UTF-8",
  time: "milliseconds",
  zone_guessed: false,
  first: 0,
  last: 1,
};

/** Links need one, and it leads nowhere. */
const router = createRouter({ routeTree: createRootRoute(), history: createMemoryHistory() });

/** The words of a row, one line for each element. */
function row(shown: RunFile, others: RunFile[] = []) {
  const markup = renderToStaticMarkup(
    <RouterContextProvider router={router}>
      <QueryClientProvider client={new QueryClient()}>
        <RunFileRow file={shown} files={[shown, ...others]} />
      </QueryClientProvider>
    </RouterContextProvider>,
  );
  return markup.replaceAll(/<[^>]+>/g, "\n").split(/\s*\n\s*/);
}

test("a file that was read says what is in it", () => {
  const lines = row(file({ outcome: read }));
  expect(lines).toContain("1,607,440 requests. CSV, semicolon, with header.");
  expect(lines).toContain(text.files.cutOff);
  // The cut-off line is one of the three.
  expect(lines).toContain("2 broken lines were skipped.");
  expect(lines).toContain("1 optional column is missing.");
});

test("each state of a file has its own words", () => {
  expect(row(file({ state: "waiting" }))).toContain(text.files.waiting);
  expect(row(file({ state: "reading", bytes_read: 430 }))).toContain("43%");
  expect(row(file({ state: "uploading", missing: [1] }))).toContain(text.files.half);
  expect(row(file({ state: "failed" }))).toContain(text.files.readAgain);
  expect(row(file({ left_out: true, outcome: read }))).toContain(text.files.useIt);
});

test("a refused file says what is wrong and offers what helps", () => {
  const refused = (outcome: ReadOutcome) => row(file({ state: "refused", outcome }), [other]);
  const other = file({ id: "o", name: "first.jtl" });
  const broken = refused({
    kind: "refused",
    code: "too_many_broken",
    broken: 42,
    total: 1_000,
    first: 88_214,
  });
  expect(broken).toContain(
    "42 of 1,000 lines are broken, the first on line 88,214. Results from it would mislead.",
  );
  expect(broken).toContain(text.files.useAnyway);
  const same = refused({ kind: "refused", code: "duplicate", of: "o" });
  expect(same.join(" ")).toContain("the same file as first.jtl");
  const large = refused({ kind: "refused", code: "too_large", limit: 20_000_000_000 });
  expect(large.join(" ")).toContain("larger than 20 GB");
  const date = refused({ kind: "refused", code: "ambiguous_date", line: 2 });
  expect(date).toContain(text.files.dayFirst);
  expect(date).toContain(text.files.leaveOut);
});

const named = (...names: string[]) => guessRun(names.map((name) => ({ name, kind: "jtl" })));

test("a file of metrics says what is in it, and leads to no script", () => {
  const outcome: ReadOutcome = {
    kind: "metrics",
    columns: ["cpu", "db_pool"],
    rows: 121,
    broken: 0,
    without_zone: true,
    first: 0,
    last: 1,
  };
  const said = row(file({ name: "metrics.csv", kind: "metrics", outcome })).join(" ");
  expect(said).toContain("2 curves. 121 rows.");
  expect(said).not.toContain(text.parsed.link);
  // It says nothing about which kind of run it was.
  expect(guessRun([file({ name: "stress.csv", kind: "metrics" })])).toEqual({
    name: null,
    kind: null,
  });
});

test("the names of the files say what kind of run it was", () => {
  expect(named("stress_2-b.jtl.gz")).toEqual({ name: "Stress 2 b", kind: "stress" });
  expect(named("results.jtl", "Baseline.jmx")).toEqual({ name: "Results", kind: "baseline" });
  expect(guessRun([])).toEqual({ name: null, kind: null });
});

test("every reason for a refusal is a whole sentence", () => {
  const refusals: Refusal[] = [
    { code: "empty" },
    { code: "not_text" },
    { code: "damaged_archive" },
    { code: "archive_files", files: 3 },
    { code: "archive_kind" },
    { code: "too_large", limit: 1 },
    { code: "doctype", line: 1 },
    { code: "too_deep", line: 1, limit: 100 },
    { code: "too_many_elements", limit: 1 },
    { code: "value_too_long", line: 1, limit: 1 },
    { code: "broken_xml", line: 1 },
    { code: "not_a_jmx", line: 1 },
    { code: "not_a_jtl", line: 1 },
    { code: "missing_column", line: 1, column: "label", setting: "x" },
    { code: "unknown_time", line: 1 },
    { code: "ambiguous_date", line: 1 },
    { code: "averages", line: 1 },
    { code: "too_many_broken", broken: 1, total: 2, first: 1 },
    { code: "not_a_log" },
    { code: "no_times" },
    { code: "no_numbers" },
    { code: "too_many_series", limit: 50 },
    { code: "jmeter_results" },
    { code: "duplicate", of: "gone" },
  ];
  expect(new Set(refusals.map(({ code }) => code))).toEqual(new Set(Object.keys(text.refusals)));
  for (const refusal of refusals) expect(whyRefused(refusal, [])).toMatch(/^[^{}]+\.$/u);
});

test("a size is written in the unit that keeps it short", () => {
  expect([1, 999, 1_500, 999_999, 612_000_000, 1_900_000_000].map(size)).toEqual([
    "1 byte",
    "999 bytes",
    "1.5 kB",
    "1 MB",
    "612 MB",
    "1.9 GB",
  ]);
});

test("what was read says which files aren't all here, and counts a cut-off line once", () => {
  const files = [
    file({ id: "s", name: "script.jmx", kind: "jmx", state: "uploading", missing: [1] }),
    file({ outcome: read }),
  ];
  const markup = renderToStaticMarkup(<ScriptFindings files={files} found={undefined} />);
  const words = text.parsed.findings;
  expect(markup).toContain(fill(words.half, { name: "script.jmx" }));
  expect(markup).toContain(fill(words.broken.many, { name: "stress-2.jtl", count: "2" }));
  expect(markup).toContain(fill(words.lines, { lines: "4, 9" }));
  expect(markup).toContain(fill(words.cutOff, { name: "stress-2.jtl" }));
});

test("a load the script leaves empty is said to be not set", () => {
  const none = { value: null, written: "" };
  const rows = aboutLoad({
    element: "e",
    stage: "main",
    on_error: "continue",
    shape: { threads: none, ramp_up: none, loops: none, delay: null, duration: null },
  });
  expect(rows.map(({ value }) => value).slice(0, 3)).toEqual(
    Array.from({ length: 3 }, () => text.parsed.load.notSet),
  );
});
