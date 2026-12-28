import type { RunFile } from "../generated/RunFile";
import type { ScriptResults } from "../generated/script/ScriptResults";
import type { ElementId } from "../generated/script/ElementId";
import { fill, text } from "../text/en";
import { whyRefused } from "../text/refusal";
import { amount } from "../text/size";
import { counted } from "../text/when";
import { boxLook } from "./box";
import { DependencyRow } from "./DependencyRow";
import { Finding } from "./Finding";
import { LabelRow } from "./LabelRow";
import { List, ListRow } from "./List";
import { Notice } from "./Notice";
import { useStep } from "./ScriptContext";
import { Sentence } from "./Sentence";
import { ShortList } from "./ShortList";
import { StepLink } from "./StepLink";

const words = text.parsed.findings;

const sum = (rows: readonly { rows: number }[]) => rows.reduce((all, one) => all + one.rows, 0);

/** What is wrong with a file. */
function aboutFile(file: RunFile, files: readonly RunFile[]) {
  const { id, name, outcome, left_out } = file;
  if (left_out) return [];
  if (file.state === "uploading")
    return [<Finding key={id} title={fill(words.half, { name })} why={words.halfWhy} />];
  if (file.state === "failed")
    return [<Finding key={id} title={fill(words.failed, { name })} why={words.failedWhy} />];
  if (outcome?.kind === "refused")
    return [
      <Finding key={id} title={fill(words.refused, { name })} why={whyRefused(outcome, files)} />,
    ];
  if (outcome?.kind !== "jtl") return [];
  const { cut_off, missing } = outcome;
  // A line that the end of the file cuts off is among the broken ones, and always the last.
  const isListed = outcome.broken_lines.length === outcome.broken;
  const broken = outcome.broken - (cut_off ? 1 : 0);
  const listed = outcome.broken_lines.slice(0, isListed ? broken : undefined);
  const lines = listed.map(amount).join(", ");
  const others = broken - listed.length;
  return [
    broken > 0 ? (
      <Finding
        key={`${id} broken`}
        title={fill(counted(words.broken, broken), { name })}
        why={fill(others > 0 ? words.linesAndMore : words.lines, { lines, others: amount(others) })}
      />
    ) : null,
    cut_off ? (
      <Finding key={`${id} end`} title={fill(words.cutOff, { name })} why={words.cutOffWhy} />
    ) : null,
    missing.length > 0 ? (
      <Finding
        key={`${id} missing`}
        title={fill(counted(words.missing, missing.length), { name })}
        why={words.missingWhy}
      >
        <List label={fill(counted(words.missing, missing.length), { name })}>
          {missing.map(({ column, setting }) => (
            <ListRow key={column} title={column} detail={fill(words.setting, { setting })} />
          ))}
        </List>
      </Finding>
    ) : null,
  ].filter((one) => one !== null);
}

/** Several steps can have the same name, so this one also says its number. */
function PlacedAt({ line, id }: { line: string; id: ElementId }) {
  const step = useStep(id);
  if (!step) return words.gone;
  return (
    <Sentence line={line} parts={{ step: <StepLink id={id} />, number: amount(step.number) }} />
  );
}

function aboutLabels({ unmatched, unlisted, guesses, chosen, elements }: ScriptResults) {
  const lost = sum(unmatched) + unlisted;
  // Only the first thousand pairs of a label and a step are listed.
  const guessed = elements.reduce((all, one) => all + one.guessed, 0);
  const notListed = guessed - sum(guesses);
  // A choice counts for the whole label, so each one is a single row.
  const labels = [...Map.groupBy(guesses, ({ label }) => label)];
  return [
    unmatched.length > 0 ? (
      <Finding
        key="unmatched"
        title={counted(words.unmatched, unmatched.length)}
        why={
          counted(words.unmatchedWhy, lost) +
          (unlisted > 0 ? ` ${counted(words.unlisted, unlisted)}` : "")
        }
      >
        <ShortList label={counted(words.unmatched, unmatched.length)} rows={unmatched}>
          {({ label, reason, rows }) => (
            <LabelRow
              key={`${reason} ${label}`}
              label={label}
              detail={words.reasons[reason]}
              rows={rows}
            />
          )}
        </ShortList>
      </Finding>
    ) : null,
    guesses.length > 0 ? (
      <Finding
        key="guesses"
        title={counted(words.guesses, guessed)}
        why={words.guessesWhy + (notListed > 0 ? ` ${counted(words.unlisted, notListed)}` : "")}
      >
        <ShortList label={counted(words.guesses, guessed)} rows={labels}>
          {([label, places]) => (
            <LabelRow
              key={label}
              label={label}
              detail={places.map(({ element, rows }) => (
                <span key={element} className="block">
                  <PlacedAt line={counted(words.guessedAs, rows)} id={element} />
                </span>
              ))}
              rows={sum(places)}
            />
          )}
        </ShortList>
      </Finding>
    ) : null,
    chosen.length > 0 ? (
      <Finding key="chosen" title={counted(words.chosen, chosen.length)} why={words.chosenWhy}>
        <ShortList label={counted(words.chosen, chosen.length)} rows={chosen}>
          {({ label, element }) => (
            <LabelRow
              key={label}
              label={label}
              detail={<PlacedAt line={words.chosenAs} id={element} />}
              chosen
            />
          )}
        </ShortList>
      </Finding>
    ) : null,
  ];
}

function aboutDependencies({ dependencies }: ScriptResults) {
  const open = dependencies.filter(({ said }) => said === null);
  const kinds = {
    contradicted: open.filter(({ check }) => check === "contradicted"),
    guessed: open.filter(({ check, guess }) => guess && check !== "contradicted"),
    answered: dependencies.filter(({ said }) => said !== null),
  };
  return (["contradicted", "guessed", "answered"] as const).map((kind) => {
    const found = kinds[kind];
    if (found.length === 0) return null;
    const title = counted(words.dependencies[kind], found.length);
    return (
      <Finding key={kind} title={title} why={words.dependencies[`${kind}Why`]}>
        <ShortList label={title} rows={found}>
          {(one) => <DependencyRow key={one.dependency.id} one={one} />}
        </ShortList>
      </Finding>
    );
  });
}

function aboutScript(found: ScriptResults) {
  const { problems, gaps, without_source, unfollowed, without_thread, hidden, skipped } = found;
  return [
    problems.length > 0 ? (
      <Finding
        key="problems"
        title={counted(words.problems, problems.length)}
        why={words.problemsWhy}
      >
        <ShortList label={counted(words.problems, problems.length)} rows={problems}>
          {({ element, kind, file }) => (
            <ListRow
              key={`${element} ${kind}`}
              title={<StepLink id={element} />}
              detail={fill(words.kinds[kind], { file: file ?? words.aFile })}
            />
          )}
        </ShortList>
      </Finding>
    ) : null,
    gaps.length > 0 ? (
      <Finding key="gaps" title={counted(words.gaps, gaps.length)} why={words.gapsWhy}>
        <ShortList label={counted(words.gaps, gaps.length)} rows={gaps}>
          {({ element, content_hash }) => (
            <ListRow key={`${element} ${content_hash}`} title={<StepLink id={element} />} />
          )}
        </ShortList>
      </Finding>
    ) : null,
    without_source.length > 0 ? (
      <Finding
        key="sources"
        title={counted(words.withoutSource, without_source.length)}
        why={words.withoutSourceWhy}
      >
        <ShortList
          label={counted(words.withoutSource, without_source.length)}
          rows={without_source}
        >
          {({ element, variable }) => (
            <ListRow
              key={`${element} ${variable}`}
              title={<code>{variable}</code>}
              detail={<Sentence line={words.readBy} parts={{ step: <StepLink id={element} /> }} />}
            />
          )}
        </ShortList>
      </Finding>
    ) : null,
    unfollowed > 0 ? (
      <Finding
        key="unfollowed"
        title={counted(words.unfollowed, unfollowed)}
        why={words.unfollowedWhy}
      />
    ) : null,
    without_thread > 0 ? (
      <Finding
        key="thread"
        title={counted(words.withoutThread, without_thread)}
        why={words.withoutThreadWhy}
      />
    ) : null,
    hidden.length > 0 ? (
      <Finding key="hidden" title={counted(words.hidden, hidden.length)} why={words.hiddenWhy}>
        <ShortList label={counted(words.hidden, hidden.length)} rows={hidden}>
          {(element) => <ListRow key={element} title={<StepLink id={element} />} />}
        </ShortList>
      </Finding>
    ) : null,
    skipped.length > 0 ? (
      <Finding key="skipped" title={counted(words.skipped, skipped.length)} why={words.skippedWhy}>
        <ShortList label={counted(words.skipped, skipped.length)} rows={skipped}>
          {({ element, because_of, times }) => (
            <ListRow
              key={`${element} ${because_of}`}
              title={<StepLink id={element} />}
              detail={
                <Sentence
                  line={counted(words.skippedBy, times)}
                  parts={{ step: <StepLink id={because_of} /> }}
                />
              }
            />
          )}
        </ShortList>
      </Finding>
    ) : null,
  ];
}

/** Everything that was guessed, didn't fit or couldn't be read. */
export function ScriptFindings({
  files,
  found,
}: {
  files: readonly RunFile[];
  found: ScriptResults | undefined;
}) {
  const all = [
    ...files.flatMap((file) => aboutFile(file, files)),
    ...(found ? [...aboutLabels(found), ...aboutDependencies(found), ...aboutScript(found)] : []),
  ].filter((one) => one !== null);
  if (all.length === 0) {
    if (!found) return null;
    const hasRows = found.elements.some(({ matched, guessed }) => matched + guessed > 0);
    return <Notice tone="news" title={hasRows ? words.fine : words.noResults} />;
  }
  return (
    <section aria-labelledby="findings" className={`flex flex-col gap-2 ${boxLook}`}>
      <h2 id="findings" className="title text-xl">
        {words.title}
      </h2>
      <List label={words.title}>{all}</List>
    </section>
  );
}
