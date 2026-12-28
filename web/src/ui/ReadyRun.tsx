import { type ReactNode, useState } from "react";

import type { DemoRun, Difference, Guess } from "../api/results";
import type { Slas } from "../generated/analysis/Slas";
import { fill, text } from "../text/en";
import { day, hour } from "../text/when";
import { boxLook } from "./box";
import { Button } from "./Button";
import { List, ListRow } from "./List";
import { PageTitle } from "./PageTitle";
import { type Decision, ReadRunFiles } from "./ReadRunFiles";
import { RunResults } from "./RunResults";
import { SlaBars } from "./SlaBars";
import { SlaBox } from "./SlaBox";
import { useKeptFocus } from "./useKeptFocus";

const words = text.results;
/** An edge moves in this many steps over the whole run, and this many stay between two edges. */
const EDGE_STEPS = 300;
const EDGES_APART = 10;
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
  run: DemoRun;
  /** Links at the end of the title. */
  end: ReactNode;
  onPut: () => void;
};

/** A run whose files are read: its numbers, its phases, and everything that was guessed. */
export function ReadyRun({ run, end, onPut }: Props) {
  useKeptFocus();
  const [sla, setSla] = useState<Slas | null>(run.sla);
  const [moved, setMoved] = useState<readonly number[] | null>(null);
  const [decided, setDecided] = useState<ReadonlyMap<string, Decision>>(new Map());
  const [removed, setRemoved] = useState<readonly string[]>([]);
  const { name, start, lasts, compared } = run;
  const files = run.files.filter((file) => !removed.includes(file.name));
  const undecided = files.find((file) => file.wrong === "broken" && !decided.has(file.name));
  const result = run.analyze(sla, moved ?? run.edges);
  const when = fill(words.when, {
    day: day(start),
    start: hour(start),
    end: hour(start + lasts),
  });
  const waits = () => {
    if (undecided) return fill(words.put.decide, { name: undecided.name });
    return sla ? words.put.ready : words.put.sla;
  };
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
            <RunResults
              result={result}
              limits={
                <SlaBox sla={sla} onChange={setSla}>
                  {sla ? <SlaBars result={result} /> : null}
                </SlaBox>
              }
              // The first run asks for it first.
              limitsFirst={run.sla === null}
              edges={{
                said: [moved ? words.phases.moved : words.phases.guessed],
                canGoBack: moved !== null,
                step: lasts / EDGE_STEPS,
                apart: EDGES_APART,
                onMove: setMoved,
                onBack: () => {
                  setMoved(null);
                },
              }}
            >
              {compared ? <Differences {...compared} /> : null}
            </RunResults>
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
