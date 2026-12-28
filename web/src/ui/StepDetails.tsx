import { type ReactNode, useEffect, useRef } from "react";

import type { ScriptResults } from "../generated/script/ScriptResults";
import { fill, text } from "../text/en";
import { aboutAssertion, aboutLoad } from "../text/script";
import { counted } from "../text/when";
import { boxLook } from "./box";
import { DependencyRow } from "./DependencyRow";
import { ListRow } from "./List";
import { kindOf, position } from "./ScriptTree";
import { Sentence } from "./Sentence";
import { ShortList } from "./ShortList";
import { StepLink } from "./StepLink";
import { above, type Step, type Steps } from "./steps";

const words = text.parsed.step;

function Part({ title, children }: { title: string; children: ReactNode }) {
  return (
    <section className="flex flex-col gap-2">
      <h3 className="font-semibold">{title}</h3>
      {children}
    </section>
  );
}

/** Variables, separated by commas. */
const Names = ({ line, names }: { line: string; names: readonly string[] }) =>
  names.length > 0 ? (
    <p className="wrap-anywhere">
      <Sentence line={line} parts={{ names: <code>{names.join(", ")}</code> }} />
    </p>
  ) : null;

/** Everything known about one step. */
export function StepDetails({
  step,
  steps,
  found,
  jumps,
}: {
  step: Step;
  steps: Steps;
  found: ScriptResults;
  jumps: number;
}) {
  const heading = useRef<HTMLHeadingElement>(null);
  // Someone came here from a link further up.
  useEffect(() => {
    if (jumps > 0) heading.current?.focus();
  }, [jumps]);
  const { element, matched, guessed } = step;
  const { id } = element;
  const path = above(step);
  const around = new Set([id, ...path.map((one) => one.element.id)]);
  const load = found.load.find((one) => one.element === id);
  const checks =
    element.kind === "sampler" || typeof element.kind === "object"
      ? found.assertions.filter(({ on }) => on === null || around.has(on))
      : found.assertions.filter(({ on }) => on === id);
  const variables = found.variables.find((one) => one.element === id);
  const needs = found.dependencies.filter(({ dependency }) => dependency.to === id);
  const gives = found.dependencies.filter(({ dependency }) => dependency.from === id);
  const gaps = found.gaps.filter((one) => one.element === id);
  const skipped = found.skipped.filter((one) => one.element === id);
  const rows = matched + guessed;
  return (
    <section aria-labelledby="step" className={`flex flex-col gap-5 ${boxLook}`}>
      <div className="flex flex-col gap-1">
        <h2 id="step" ref={heading} tabIndex={-1} className="title text-xl wrap-anywhere">
          {element.name}
        </h2>
        <p className="text-sm text-ink-muted">
          {kindOf(step)}. {position(step, steps)}
        </p>
        {path.length > 0 ? (
          <p className="text-sm wrap-anywhere text-ink-muted">
            {fill(words.inside, { path: path.map((one) => one.element.name).join(" › ") })}
          </p>
        ) : null}
      </div>
      <div className="flex flex-col gap-1 empty:hidden">
        {element.enabled ? null : <p>{words.off}</p>}
        {element.is_user_action ? <p>{words.userAction}</p> : null}
        {rows > 0 ? <p>{counted(words.rows, rows)}</p> : null}
        {guessed > 0 ? <p>{counted(words.guessed, guessed)}</p> : null}
        {found.hidden.includes(id) ? <p>{words.hidden}</p> : null}
        {skipped.map(({ because_of, times }) => (
          <p key={because_of}>
            <Sentence
              line={counted(text.parsed.findings.skippedBy, times)}
              parts={{ step: <StepLink id={because_of} /> }}
            />
          </p>
        ))}
      </div>
      {load ? (
        <Part title={words.load}>
          <dl className="grid grid-cols-2 gap-x-4 gap-y-1">
            {aboutLoad(load).map(({ name, value }) => (
              <div key={name} className="contents">
                <dt className="text-ink-muted">{name}</dt>
                <dd className="wrap-anywhere">{value}</dd>
              </div>
            ))}
          </dl>
        </Part>
      ) : null}
      {variables ? (
        <Part title={words.variables}>
          <Names line={words.reads} names={variables.reads} />
          <Names line={words.sets} names={variables.sets} />
        </Part>
      ) : null}
      {needs.length > 0 ? (
        <Part title={words.needs}>
          <ShortList key={id} label={words.needs} rows={needs}>
            {(one) => <DependencyRow key={one.dependency.id} one={one} />}
          </ShortList>
        </Part>
      ) : null}
      {gives.length > 0 ? (
        <Part title={words.gives}>
          <ShortList key={id} label={words.gives} rows={gives}>
            {(one) => <DependencyRow key={one.dependency.id} one={one} />}
          </ShortList>
        </Part>
      ) : null}
      {checks.length > 0 ? (
        <Part title={words.checks}>
          <ShortList key={id} label={words.checks} rows={checks}>
            {(one, at) => (
              <ListRow
                key={at}
                title={one.name}
                detail={<span className="wrap-anywhere">{aboutAssertion(one)}</span>}
              />
            )}
          </ShortList>
        </Part>
      ) : null}
      {gaps.length > 0 ? (
        <Part title={words.gaps}>
          <p className="text-sm text-ink-muted">{text.parsed.findings.gapsWhy}</p>
          {gaps.map(({ content_hash, excerpt }) => (
            <pre
              key={content_hash}
              // oxlint-disable-next-line jsx-a11y/no-noninteractive-tabindex -- this scrolls, so the keyboard has to reach it
              tabIndex={0}
              className="max-h-80 overflow-auto rounded-m border border-border-soft bg-surface-field p-3 text-sm"
            >
              {excerpt || words.elsewhere}
            </pre>
          ))}
        </Part>
      ) : null}
    </section>
  );
}
