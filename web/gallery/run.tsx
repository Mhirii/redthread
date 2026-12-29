import { asItComes } from "../src/api/forms";
import type { ReadOutcome } from "../src/generated/reading/ReadOutcome";
import type { RunFile } from "../src/generated/RunFile";
import { useUploads } from "../src/state/uploads";
import { GuessedForYou } from "../src/ui/GuessedForYou";
import { List } from "../src/ui/List";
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
