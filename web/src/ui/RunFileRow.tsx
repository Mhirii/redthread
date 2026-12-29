import { useMutation, useQueryClient } from "@tanstack/react-query";

import { api } from "../api";
import { ApiFailure } from "../api/client";
import { runQuery } from "../api/queries";
import type { FileSettings } from "../generated/FileSettings";
import type { ReadOutcome } from "../generated/reading/ReadOutcome";
import type { RunFile } from "../generated/RunFile";
import { sendAgain, useUploads } from "../state/uploads";
import { fill, text } from "../text/en";
import { whyRefused } from "../text/refusal";
import { size } from "../text/size";
import { counted } from "../text/when";
import { Button } from "./Button";
import { FileLine } from "./FileLine";
import { ListRow } from "./List";
import { ErrorNotice, whatWentWrong } from "./Notice";
import { ProgressBar } from "./Progress";
import { RowLink } from "./RowLink";

const words = text.files;
const delimiters: Record<string, string> = words.delimiters;

/** What was found in a file that could be read. */
function Found({ outcome }: { outcome: Exclude<ReadOutcome, { kind: "refused" }> }) {
  if (outcome.kind === "jmx") {
    return <FileLine sign="good">{counted(words.elements, outcome.elements)}</FileLine>;
  }
  if (outcome.kind === "log") {
    return <FileLine sign="good">{counted(words.entries, outcome.entries)}</FileLine>;
  }
  if (outcome.kind === "metrics") {
    return (
      <>
        <FileLine sign="good">
          {counted(words.curves, outcome.columns.length)} {counted(words.rows, outcome.rows)}
        </FileLine>
        {outcome.broken > 0 ? (
          <FileLine sign="look">{counted(words.broken, outcome.broken)}</FileLine>
        ) : null}
      </>
    );
  }
  const { rows, layout, broken, cut_off, missing } = outcome;
  const how =
    layout.kind === "xml"
      ? words.xml
      : fill(layout.header ? words.csv : words.csvWithoutHeader, {
          delimiter: delimiters[layout.delimiter] ?? layout.delimiter,
        });
  // The one at the end is among the broken ones.
  const others = broken - (cut_off ? 1 : 0);
  return (
    <>
      <FileLine sign="good">
        {counted(words.requests, rows)} {how}
      </FileLine>
      {cut_off ? <FileLine>{words.cutOff}</FileLine> : null}
      {others > 0 ? <FileLine sign="look">{counted(words.broken, others)}</FileLine> : null}
      {missing.length > 0 ? <FileLine>{counted(words.missing, missing.length)}</FileLine> : null}
    </>
  );
}

const percentOf = (done: number, all: number) => Math.min(100, Math.floor((done / all) * 100));

export function RunFileRow({ file, files }: { file: RunFile; files: readonly RunFile[] }) {
  const queries = useQueryClient();
  const sending = useUploads((state) => state.sending[file.id]);
  const refresh = async () => queries.invalidateQueries(runQuery(file.run));
  const change = useMutation({
    mutationFn: async (next: Partial<FileSettings>) => {
      const { settings, left_out, main_script } = file;
      await api.changeFile(file.id, { settings, left_out, main_script, ...next });
      await queries.invalidateQueries(runQuery(file.run));
    },
  });
  const press = (name: string, next: Partial<FileSettings>, main = false) => (
    <Button
      size="s"
      look={main ? "main" : "plain"}
      aria-label={fill(words.aboutFile, { action: name, name: file.name })}
      working={change.isPending}
      onClick={() => {
        change.mutate(next);
      }}
    >
      {name}
    </Button>
  );
  const settings = (more: Partial<RunFile["settings"]>) => ({
    settings: { ...file.settings, ...more },
  });

  const state = () => {
    if (file.left_out) return <FileLine>{words.leftOut}</FileLine>;
    if (file.state === "uploading") {
      if (sending?.failure)
        return <FileLine sign="look">{whatWentWrong(new ApiFailure(sending.failure))}</FileLine>;
      if (!sending) return <FileLine sign="look">{words.half}</FileLine>;
      return <ProgressBar label={words.sending} percent={percentOf(sending.sent, file.size)} />;
    }
    if (file.state === "waiting") return <FileLine>{words.waiting}</FileLine>;
    if (file.state === "reading") {
      return <ProgressBar label={words.reading} percent={percentOf(file.bytes_read, file.size)} />;
    }
    if (file.state === "failed") return <FileLine sign="look">{words.failed}</FileLine>;
    if (!file.outcome) return null;
    if (file.outcome.kind === "refused") {
      return <FileLine sign="look">{whyRefused(file.outcome, files)}</FileLine>;
    }
    return (
      <>
        <Found outcome={file.outcome} />
        {file.main_script ? <FileLine>{words.main}</FileLine> : null}
      </>
    );
  };

  const actions = () => {
    if (file.left_out) return press(words.useIt, { left_out: false });
    if (file.state === "uploading") {
      const stopped = sending?.failure;
      return sending && !stopped ? null : (
        <>
          {stopped ? (
            <Button
              size="s"
              aria-label={fill(words.aboutFile, { action: words.sendAgain, name: file.name })}
              onClick={() => sendAgain(file, refresh)}
            >
              {words.sendAgain}
            </Button>
          ) : null}
          {press(words.leaveOut, { left_out: true })}
        </>
      );
    }
    const leaveOut = press(words.leaveOut, { left_out: true });
    if (file.state === "failed") {
      return (
        <>
          {press(words.readAgain, {})}
          {leaveOut}
        </>
      );
    }
    const refused = file.outcome?.kind === "refused" ? file.outcome.code : null;
    if (refused === "too_many_broken") {
      return (
        <>
          {press(words.leaveOut, { left_out: true }, true)}
          {press(words.useAnyway, settings({ accept_broken: true }))}
        </>
      );
    }
    if (refused === "ambiguous_date") {
      return (
        <>
          {press(words.dayFirst, settings({ date_order: "day_first" }))}
          {press(words.monthFirst, settings({ date_order: "month_first" }))}
          {leaveOut}
        </>
      );
    }
    if (file.state !== "read" && !refused) return null;
    // Someone chose between several scripts, and can still choose another one.
    const isOther = file.kind === "jmx" && !refused && !file.main_script;
    const canChange = isOther && files.some((one) => one.main_script && !one.left_out);
    return (
      <>
        {leaveOut}
        {canChange ? press(words.makeMain, { main_script: true }) : null}
        {refused || file.kind === "metrics" || file.kind === "log" ? null : (
          <span className="flex items-center">
            <RowLink to="/runs/$run/script" params={{ run: file.run }}>
              {text.parsed.link}
            </RowLink>
          </span>
        )}
      </>
    );
  };

  const buttons = actions();
  return (
    <ListRow
      title={file.name}
      end={size(file.size)}
      past={file.left_out}
      below={
        <div className="flex flex-col gap-1">
          {state()}
          <ErrorNotice error={change.error} />
          {buttons ? <div className="mt-1 flex flex-wrap gap-2">{buttons}</div> : null}
        </div>
      }
    />
  );
}
