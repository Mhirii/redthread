import { useQuery } from "@tanstack/react-query";
import { useState } from "react";

import { toFetchQuery } from "../api/queries";
import type { FetchReason } from "../generated/FetchReason";
import type { FromTo } from "../generated/FromTo";
import type { ListedRun } from "../generated/ListedRun";
import type { RowToFetch } from "../generated/RowToFetch";
import { fill, text } from "../text/en";
import { day, hour, when } from "../text/when";
import { boxLook } from "./box";
import { Button } from "./Button";
import { List, ListRow } from "./List";
import { ErrorNotice } from "./Notice";
import { runName } from "./runName";
import { toast } from "./toast";

const words = text.runs.toFetch;

/** The others are one press away. */
const SHOWN = 5;

const zone = () => Intl.DateTimeFormat().resolvedOptions().timeZone;

const what = ({ kind, text: said }: RowToFetch) => (kind === "text" ? said : words.what[kind]);

const time = ({ from, to }: FromTo) =>
  fill(words.time, {
    from: `${day(from)}, ${hour(from)}`,
    to: day(from) === day(to) ? hour(to) : when(to),
  });

const reason = ({ kind, title }: FetchReason) => fill(words.why[kind], { title });

/** Makes sense to someone who has never seen Redthread. */
function asText(row: RowToFetch, nameOf: (run: string) => string): string {
  const withZone = (one: FromTo) => fill(words.inZone, { time: time(one), zone: zone() });
  const lines = [what(row)];
  if (row.run) lines.push(fill(words.copy.run, { run: nameOf(row.run) }));
  if (row.time) lines.push(fill(words.copy.time, { time: withZone(row.time) }));
  if (row.compare) lines.push(fill(words.copy.compare, { time: withZone(row.compare.time) }));
  lines.push(fill(words.copy.why, { why: row.why.map(reason).join(" ") }));
  return lines.join("\n   ");
}

export function listAsText(
  rows: readonly RowToFetch[],
  campaign: string,
  nameOf: (run: string) => string,
): string {
  const numbered = rows.map((row, index) => `${index + 1}. ${asText(row, nameOf)}`);
  return [fill(words.copy.title, { campaign }), ...numbered].join("\n\n");
}

/** Which data would bring the team further, and the list to send to whoever has it. */
export function ToFetch({
  campaign,
  name,
  runs,
  withResults,
}: {
  campaign: string;
  name: string;
  runs: readonly ListedRun[];
  /** How many of the runs have results. */
  withResults: number;
}) {
  const { data, error } = useQuery(toFetchQuery(campaign, withResults));
  const [all, setAll] = useState(false);
  if (error) return <ErrorNotice error={error} />;
  if (!data || data.rows.length === 0) return null;
  const { rows, for_others: forOthers } = data;
  const nameOf = (id: string) => {
    const found = runs.find(({ run }) => run.id === id);
    return found ? runName(found.run) : "";
  };
  const copied = listAsText(forOthers, name, nameOf);
  const copy = async () => {
    try {
      await navigator.clipboard.writeText(copied);
      toast({ message: words.copied });
    } catch {
      // Without HTTPS, a browser gives no page its clipboard.
      toast({ message: words.notCopied, long: true });
    }
  };
  const shown = all ? rows : rows.slice(0, SHOWN);
  return (
    <section aria-labelledby="to-fetch" className={`flex flex-col gap-4 ${boxLook}`}>
      <div className="flex flex-wrap items-start justify-between gap-3">
        <div className="min-w-0">
          <h2 id="to-fetch" className="title text-xl">
            {fill(words.title, { count: String(rows.length) })}
          </h2>
          <p className="mt-1 text-ink-muted">{fill(words.intro, { zone: zone() })}</p>
        </div>
        {forOthers.length > 0 ? <Button onClick={() => void copy()}>{words.copyAll}</Button> : null}
      </div>
      <List label={words.label}>
        {shown.map((row) => (
          <ListRow
            key={`${row.run ?? ""} ${row.kind} ${row.text}`}
            title={what(row)}
            detail={
              <>
                {row.time ? <span className="block">{time(row.time)}</span> : null}
                {row.compare ? (
                  <span className="block">
                    {fill(words.compare, {
                      time: time(row.compare.time),
                      run: nameOf(row.compare.run),
                    })}
                  </span>
                ) : null}
                <span className="block">{row.why.map(reason).join(" ")}</span>
                {row.already_here.length > 0 ? (
                  <span className="block">
                    {fill(words.here, { files: row.already_here.join(", ") })}
                  </span>
                ) : null}
              </>
            }
            end={row.run ? nameOf(row.run) : null}
          />
        ))}
      </List>
      {rows.length > SHOWN && !all ? (
        <div>
          <Button
            onClick={() => {
              setAll(true);
            }}
          >
            {fill(words.more, { count: String(rows.length - SHOWN) })}
          </Button>
        </div>
      ) : null}
    </section>
  );
}
