import type { LogReport } from "../generated/reading/LogReport";
import type { RunFile } from "../generated/RunFile";
import { fill, text } from "../text/en";
import { amount } from "../text/size";
import { counted, moment } from "../text/when";
import { boxLook } from "./box";
import { FileLine } from "./FileLine";
import { List, ListRow } from "./List";
import { Table } from "./Table";

const words = text.loadGenerator;

/** When it happened, and how often. */
function whenOf({ count, first, last }: { count: number; first: number; last: number }) {
  if (count === 1) return fill(words.once, { time: moment(first) });
  return fill(words.often, { count: amount(count), first: moment(first), last: moment(last) });
}

/** What one log says. Its name only shows when there are several. */
function Log({ name, log, several }: { name: string; log: LogReport; several: boolean }) {
  const { problems, messages, others } = log;
  return (
    <div className="flex flex-col gap-3">
      {several ? <h3 className="font-semibold wrap-anywhere">{name}</h3> : null}
      {problems.length === 0 && messages.length === 0 ? (
        <FileLine sign="good">{words.nothing}</FileLine>
      ) : null}
      {problems.length > 0 ? (
        <List label={fill(words.problems, { name })}>
          {problems.map((problem) => (
            <ListRow
              key={problem.problem}
              title={words.kinds[problem.problem]}
              detail={whenOf(problem)}
              below={
                <p className="text-sm text-ink-muted">
                  {words.what[problem.problem]} {fill(words.line, { line: amount(problem.line) })}
                </p>
              }
            />
          ))}
        </List>
      ) : null}
      {messages.length > 0 ? (
        <Table
          label={fill(words.messages, { name })}
          columns={[words.message, words.count, words.first, words.last]}
          rows={messages.map((one) => ({
            id: String(one.line),
            name: one.text,
            wrong: one.is_error,
            cells: [
              { value: amount(one.count) },
              { value: moment(one.first) },
              { value: moment(one.last) },
            ],
          }))}
        />
      ) : null}
      {others > 0 ? (
        <p className="text-sm text-ink-muted">{counted(words.others, others)}</p>
      ) : null}
    </div>
  );
}

/** Whether the load generator had trouble itself, as its logs tell. Nothing without a log. */
export function LogBox({ files }: { files: readonly RunFile[] }) {
  const logs = files.flatMap(({ id, name, left_out: leftOut, state, outcome }) =>
    !leftOut && state === "read" && outcome?.kind === "log" ? [{ id, name, log: outcome }] : [],
  );
  if (logs.length === 0) return null;
  return (
    <section aria-labelledby="load-generator" className={`flex flex-col gap-4 ${boxLook}`}>
      <h2 id="load-generator" tabIndex={-1} className="title text-xl outline-none">
        {words.title}
      </h2>
      {logs.map(({ id, name, log }) => (
        <Log key={id} name={name} log={log} several={logs.length > 1} />
      ))}
    </section>
  );
}
