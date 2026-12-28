import { type ReactNode, useState } from "react";

import type { Difference, Guess, RunResults } from "../api/results";
import { amountText } from "../board/amounts";
import type { Slas } from "../generated/analysis/Slas";
import { fill, text } from "../text/en";
import { amount } from "../text/size";
import { day, hour } from "../text/when";
import { boxLook } from "./box";
import { Button } from "./Button";
import { List, ListRow } from "./List";
import { overIn } from "./measured";
import { PageTitle } from "./PageTitle";
import { PhasesBox } from "./PhasesBox";
import { type Decision, ReadRunFiles } from "./ReadRunFiles";
import { SlaBars } from "./SlaBars";
import { SlaBox } from "./SlaBox";
import { Stats } from "./Stats";
import { useKeptFocus } from "./useKeptFocus";

const words = text.results;
const SIGNS = { better: "text-good", changed: "", careful: "text-symptom" } as const;

function Differences({ run, differences }: { run: string; differences: readonly Difference[] }) {
  const title = fill(words.different.title, { run });
  return (
    <section aria-labelledby="different" className={`flex flex-col gap-2 ${boxLook}`}>
      <h2 id="different" className="title text-xl">
        {title}
      </h2>
      <p className="text-sm text-ink-muted">{words.different.how}</p>
      <List label={title}>
        {differences.map((one) => (
          <ListRow
            key={one.title}
            title={<span className={SIGNS[one.sign]}>{one.title}</span>}
            detail={one.why}
          />
        ))}
      </List>
    </section>
  );
}

function GuessRow({ guess }: { guess: Guess }) {
  const [changed, setChanged] = useState(false);
  const shown = changed && guess.other ? guess.other : guess;
  return (
    <ListRow
      title={shown.title}
      detail={shown.why}
      end={
        shown.choose ? (
          <Button
            size="s"
            onClick={() => {
              setChanged(!changed);
            }}
          >
            {shown.choose}
          </Button>
        ) : null
      }
    />
  );
}

function Guesses({ guesses }: { guesses: readonly Guess[] }) {
  return (
    <section aria-labelledby="guessed" className={`flex flex-col gap-2 ${boxLook}`}>
      <h2 id="guessed" className="title text-xl">
        {text.guessed.title}
      </h2>
      <p className="text-sm text-ink-muted">{text.guessed.optional}</p>
      <List label={text.guessed.title}>
        {guesses.map((guess) => (
          <GuessRow key={guess.title} guess={guess} />
        ))}
      </List>
    </section>
  );
}

type Props = {
  run: RunResults;
  /** Links at the end of the title. */
  end: ReactNode;
  onPut: () => void;
};

/** A run whose files are read: its numbers, its phases, and everything that was guessed. */
export function ReadyRun({ run, end, onPut }: Props) {
  useKeptFocus();
  const [sla, setSla] = useState<Slas | null>(run.sla);
  const [decided, setDecided] = useState<ReadonlyMap<string, Decision>>(new Map());
  const [removed, setRemoved] = useState<readonly string[]>([]);
  const { name, start, lasts, points, actions, compared } = run;
  const files = run.files.filter((file) => !removed.includes(file.name));
  const undecided = files.find((file) => file.wrong === "broken" && !decided.has(file.name));
  const failed = points.failed.reduce((sum, share) => sum + share, 0) / points.failed.length;
  const over = sla
    ? fill(words.stats.overOf, { over: amount(overIn(actions, sla)), all: amount(actions.length) })
    : words.stats.noSla;
  const when = fill(words.when, {
    day: day(start),
    start: hour(start),
    end: hour(start + lasts),
  });
  const waits = () => {
    if (undecided) return fill(words.put.decide, { name: undecided.name });
    return sla ? words.put.ready : words.put.sla;
  };
  const slaBox = (
    <SlaBox sla={sla} onChange={setSla}>
      {sla ? <SlaBars actions={actions} sla={sla} /> : null}
    </SlaBox>
  );
  return (
    <div className="flex min-h-dvh flex-col">
      <main className="mx-auto flex w-full max-w-300 flex-1 flex-col gap-6 p-6 pb-8">
        <header className="flex flex-wrap items-end justify-between gap-4 on-board">
          <div className="flex min-w-0 flex-col gap-1">
            <PageTitle tab={fill(words.tab, { name })}>{name}</PageTitle>
            <p className="text-on-board-muted">
              {when} {compared ? fill(words.comparedWith, { run: compared.run }) : words.firstRun}
            </p>
          </div>
          <div className="flex flex-wrap gap-2">{end}</div>
        </header>
        <div className="grid items-start gap-6 lg:grid-cols-5">
          <div className="min-w-0 lg:col-span-2">
            <ReadRunFiles
              files={files}
              decided={decided}
              onDecide={(file, decision) => {
                const next = new Map(decided);
                if (decision) next.set(file, decision);
                else next.delete(file);
                setDecided(next);
              }}
              onRemove={(file) => {
                setRemoved([...removed, file]);
              }}
            />
          </div>
          <div className="flex min-w-0 flex-col gap-6 lg:col-span-3">
            <section aria-label={words.numbers} className={boxLook}>
              <Stats
                stats={[
                  { value: amount(run.requests), name: words.stats.requests },
                  { value: amount(Math.max(...points.users)), name: words.stats.users },
                  {
                    value: amountText({ type: "share", ratio: failed * 1_000_000 }),
                    name: words.stats.failed,
                  },
                  { value: over, name: words.stats.over },
                ]}
              />
            </section>
            {/* Without an SLA nothing can be judged, so the first run asks for it first. */}
            {run.sla ? null : slaBox}
            <PhasesBox run={run} sla={sla} />
            {compared ? <Differences {...compared} /> : null}
            {run.sla ? slaBox : null}
            <Guesses guesses={run.guesses} />
          </div>
        </div>
      </main>
      <footer
        aria-label={words.put.label}
        className="sticky bottom-0 z-(--layer-tools) flex flex-wrap items-center justify-between gap-3 border-t border-border-card bg-surface-bar px-8 py-3 text-on-bar"
      >
        <p id="waits" aria-live="polite" className="text-on-bar-muted">
          {waits()}
        </p>
        <Button
          look="main"
          size="l"
          disabled={undecided !== undefined || sla === null}
          aria-describedby="waits"
          onClick={onPut}
        >
          {words.put.button}
        </Button>
      </footer>
    </div>
  );
}
