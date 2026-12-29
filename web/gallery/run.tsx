import { asItComes } from "../src/api/forms";
import type { ReadOutcome } from "../src/generated/reading/ReadOutcome";
import type { RunFile } from "../src/generated/RunFile";
import { useUploads } from "../src/state/uploads";
import { GuessedForYou } from "../src/ui/GuessedForYou";
import { List } from "../src/ui/List";
import { LogBox } from "../src/ui/LogBox";
import { RunFileRow } from "../src/ui/RunFileRow";
import { ScriptState } from "../src/ui/ScriptState";

const read: ReadOutcome = {
  kind: "jtl",
  rows: 1_607_440,
  nested: 0,
  broken: 3,
  broken_lines: [4, 9, 12],
  cut_off: true,
  missing: [{ column: "Latency", setting: "jmeter.save.saveservice.latency" }],
  layout: { kind: "csv", delimiter: ";", header: true },
  packing: "none",
  encoding: "UTF-8",
  time: "day_first",
  zone_guessed: false,
  first: 0,
  last: 1,
};
const file = (name: string, more: Partial<RunFile>): RunFile => ({
  id: name,
  run: "run",
  name,
  kind: name.endsWith("jmx") ? "jmx" : name.endsWith("csv") ? "metrics" : "jtl",
  size: 598_000_000,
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
const refused = (name: string, outcome: Extract<ReadOutcome, { kind: "refused" }>) =>
  file(name, { state: "refused", outcome });

export const files = [
  file("sending.jtl", { state: "uploading", missing: [1] }),
  file("stopped.jtl", { state: "uploading", missing: [1] }),
  file("half.jtl", { state: "uploading", missing: [1] }),
  file("waiting.jtl", { state: "waiting" }),
  file("reading.jtl", { state: "reading", bytes_read: 257_000_000 }),
  file("failed.jtl", { state: "failed" }),
  file("read.jtl", {
    outcome: read,
    settings: { ...asItComes, timezone: "Europe/Zurich", date_order: "day_first" },
  }),
  file("left-out.jtl", { outcome: read, left_out: true }),
  refused("broken.jtl", {
    kind: "refused",
    code: "too_many_broken",
    broken: 42,
    total: 1_000,
    first: 88_214,
  }),
  refused("dates.jtl", { kind: "refused", code: "ambiguous_date", line: 2 }),
  file("metrics.csv", {
    kind: "metrics",
    size: 48_000,
    outcome: {
      kind: "metrics",
      columns: ["cpu", "heap_mb", "db_pool"],
      rows: 121,
      broken: 1,
      without_zone: true,
      first: 0,
      last: 1,
    },
    settings: { ...asItComes, timezone: "Europe/Zurich" },
  }),
  refused("words.csv", { kind: "refused", code: "no_times" }),
  file("main.jmx", { outcome: { kind: "jmx", elements: 50 }, main_script: true }),
  file("other.jmx", { outcome: { kind: "jmx", elements: 104 } }),
];
useUploads.setState({
  sending: {
    "sending.jtl": { sent: 257_000_000, failure: null },
    "stopped.jtl": { sent: 257_000_000, failure: "unreachable" },
  },
});

const AT = Date.UTC(2026, 2, 2, 14, 31, 7);
const logged = (name: string, more: Partial<Extract<ReadOutcome, { kind: "log" }>>) =>
  file(name, {
    kind: "log",
    outcome: {
      kind: "log",
      entries: 412,
      problems: [],
      messages: [],
      others: 0,
      zone_guessed: true,
      first: AT - 1_800_000,
      last: AT + 600_000,
      ...more,
    },
  });
const seen = { count: 1, first: AT, last: AT };

/** A log with trouble, and one without. */
export const Logs = () => (
  <LogBox
    files={[
      logged("jmeter.log", {
        problems: [
          { problem: "out_of_memory", ...seen, count: 12, last: AT + 240_000, line: 1_204 },
          { problem: "out_of_ports", ...seen, line: 1_310 },
          { problem: "lost_remote", ...seen, line: 1_402 },
        ],
        messages: [
          {
            is_error: true,
            text: "o.a.j.t.JMeterThread: Uncaught exception in thread Shop 1-12",
            ...seen,
            count: 12,
            last: AT + 240_000,
            line: 1_203,
          },
          {
            is_error: false,
            text: "o.a.j.p.h.s.HTTPHC4Impl: Took 31,204 ms for /checkout",
            ...seen,
            line: 1_099,
          },
        ],
        others: 31,
      }),
      logged("jmeter-server.log", {}),
    ]}
  />
);

/** The files of a run in every state. */
export const FileRows = () => (
  <List label="Files in every state">
    {files.map((one) => (
      <RunFileRow key={one.id} file={one} files={files} />
    ))}
  </List>
);

export const Guesses = () => <GuessedForYou files={files} />;

export const Scripts = () => (
  <>
    <ScriptState run="run" files={files} script={{ state: "failed", refusal: null }} />
    <ScriptState
      run="run"
      files={files}
      script={{
        state: "refused",
        refusal: { code: "choose_main", scripts: ["main.jmx", "other.jmx"] },
      }}
    />
    <ScriptState
      run="run"
      files={files}
      script={{ state: "refused", refusal: { code: "too_large", script: "main.jmx" } }}
    />
  </>
);
