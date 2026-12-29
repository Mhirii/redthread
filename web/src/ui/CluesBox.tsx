import { amountText } from "../board/amounts";
import type { AnalysisResult } from "../generated/analysis/AnalysisResult";
import type { Clue } from "../generated/analysis/Clue";
import type { SharedBy } from "../generated/analysis/SharedBy";
import type { RunFile } from "../generated/RunFile";
import { fill, text } from "../text/en";
import { amount } from "../text/size";
import { counted, hour, moment } from "../text/when";
import { shareText } from "./against";
import { boxLook } from "./box";
import { List, ListRow } from "./List";
import { namesIn } from "./readResult";

const words = text.results.clues;
const { sure } = text.board.panel.history;

type Seen<Type extends Clue["seen"]["type"]> = Extract<Clue["seen"], { type: Type }>;
type Sentences = { title: string; detail: string; against: string };

const time = (millis: number) => amountText({ type: "time", millis });

/** Small numbers keep one digit after the point. */
function perSecond(thousandths: number): string {
  const count = thousandths / 1000;
  return amount(count < 10 ? Math.round(count * 10) / 10 : Math.round(count));
}

function hiddenLimit(seen: Seen<"hidden_limit">): Sentences {
  const { title, detail, against } = words.hiddenLimit;
  return {
    title: fill(title, { count: perSecond(seen.throughput), users: amount(seen.users) }),
    detail: fill(detail, { users: amount(seen.most_users) }),
    against,
  };
}

/** The server counts the results files that it used, in the order of the list. Those of several load
 *  generators often have the same name. */
function fileName(number: number, files: readonly RunFile[]): string {
  const used = files.filter(
    ({ kind, state, left_out: leftOut }) => kind === "jtl" && state === "read" && !leftOut,
  );
  const name = used[number - 1]?.name;
  if (name === undefined) return text.files.another;
  const isAlone = used.filter((file) => file.name === name).length === 1;
  return isAlone ? name : fill(words.shared.sameName, { name, number: String(number) });
}

function placeOf(by: SharedBy, files: readonly RunFile[]): string {
  const { places } = words.shared;
  if (by.type === "load_generator") return fill(places.load_generator, { name: by.name });
  if (by.type === "file") return fill(places.file, { name: fileName(by.number, files) });
  if (by.type === "recorded") return fill(places.recorded, { column: by.column, name: by.value });
  return fill(by.names.length === 1 ? places.user : places.users, { names: by.names.join(", ") });
}

/** Without digits after the point. */
const share = (ratio: number) =>
  shareText(Math.round(ratio / 10_000) * 10_000, { limit: null, isOver: false });

function shared(
  seen: Seen<"shared">,
  nameOf: ReturnType<typeof namesIn>,
  files: readonly RunFile[],
): Sentences {
  const { slow, failed, detail, against } = words.shared;
  return {
    title: fill(seen.failed ? failed : slow, {
      share: share(seen.among_them),
      place: placeOf(seen.by, files),
      all: share(seen.among_all),
    }),
    detail: fill(detail, {
      request: nameOf(seen.of),
      start: hour(seen.window.start),
      end: hour(seen.window.end),
    }),
    against: against[seen.by.type],
  };
}

/** The buckets are 10 s, so a rhythm of two minutes can be a little off each time. */
function rhythm({ shortest, longest, times, first }: Seen<"rhythm">): Sentences {
  const { every, between, detail, against } = words.rhythm;
  const [from, to] = [time(shortest), time(longest)];
  return {
    title:
      from === to
        ? fill(every, { time: from, times: amount(times) })
        : fill(between, { from, to, times: amount(times) }),
    detail: fill(detail, { first: moment(first) }),
    against,
  };
}

function drift(seen: Seen<"drift">, nameOf: ReturnType<typeof namesIn>): Sentences {
  const { title, detail, against } = words.drift;
  const { window, others } = seen;
  const place = { start: hour(window.start), end: hour(window.end) };
  return {
    title: fill(title, { request: nameOf(seen.of), from: time(seen.from), to: time(seen.to) }),
    detail: others > 0 ? fill(counted(detail.others, others), place) : fill(detail.alone, place),
    against,
  };
}

function sentencesOf(
  seen: Clue["seen"],
  nameOf: ReturnType<typeof namesIn>,
  files: readonly RunFile[],
): Sentences {
  switch (seen.type) {
    case "hidden_limit":
      return hiddenLimit(seen);
    case "shared":
      return shared(seen, nameOf, files);
    case "rhythm":
      return rhythm(seen);
    default:
      return drift(seen, nameOf);
  }
}

type Props = {
  result: AnalysisResult;
  /** Of the run, for their names. */
  files: readonly RunFile[];
};

/** What stands out in a run without anyone asking. Without anything, there is no box. */
export function CluesBox({ result, files }: Props) {
  const { clues } = result;
  if (clues.length === 0) return null;
  const nameOf = namesIn(result);
  // Something stands out, and where it came from can't be seen in these results.
  const isUnknown = result.recorded === null && clues.every(({ seen }) => seen.type !== "shared");
  return (
    <section aria-labelledby="clues" className={`flex flex-col gap-2 ${boxLook}`}>
      <h2 id="clues" className="title text-xl">
        {words.title}
      </h2>
      <List label={words.title}>
        {clues.map(({ seen, confidence }) => {
          const { title, detail, against } = sentencesOf(seen, nameOf, files);
          return (
            <ListRow
              key={title}
              title={title}
              detail={detail}
              end={sure[confidence]}
              below={
                <p className="text-sm">
                  <span className="font-semibold">{words.against}</span> {against}
                </p>
              }
            />
          );
        })}
      </List>
      {isUnknown ? <p className="text-sm text-ink-muted">{words.record}</p> : null}
    </section>
  );
}
