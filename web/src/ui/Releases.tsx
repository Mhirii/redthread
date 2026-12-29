import { useQuery } from "@tanstack/react-query";
import { Link } from "@tanstack/react-router";
import { useState } from "react";

import { releasesQuery } from "../api/queries";
import type { Release } from "../generated/analysis/Release";
import type { ReleaseRun } from "../generated/analysis/ReleaseRun";
import { fill, LOCALE, text } from "../text/en";
import { counted, day, dayAndMonth, when } from "../text/when";
import { boxLook } from "./box";
import { releaseSays } from "./releaseSays";

const words = text.campaigns.releases;
const HEIGHT = 20;
/** The middle of a run's place, and how wide that is. */
const PLACE = 10;

const nameOf = ({ name, number }: ReleaseRun) =>
  name ?? fill(text.runs.unnamed, { number: String(number) });

function aboutRun(run: ReleaseRun): string {
  const about = fill(words.about, {
    name: nameOf(run),
    campaign: run.campaign_name,
    time: when(run.at),
  });
  return run.has_new_script ? `${about} ${words.newScript}` : about;
}

/** From 0 to the highest value of its own, with a dot for each run and a gap without one. */
function Line({ medians, says }: { medians: readonly (number | null)[]; says: string }) {
  const most = Math.max(...medians.map((value) => value ?? 0), 1);
  const points = medians.map((value, index) =>
    value === null
      ? null
      : `${(index + 0.5) * PLACE} ${(HEIGHT - 2 - (value / most) * (HEIGHT - 4)).toFixed(1)}`,
  );
  const line = points
    .map((point, index) => (point ? `${points[index - 1] ? "L" : "M"}${point}` : ""))
    .join("");
  const dots = points.map((point) => (point ? `M${point}L${point}` : "")).join("");
  return (
    <svg
      role="img"
      aria-label={says}
      viewBox={`0 0 ${medians.length * PLACE} ${HEIGHT}`}
      preserveAspectRatio="none"
      className="h-10 w-full overflow-visible"
    >
      <path
        d={line}
        vectorEffect="non-scaling-stroke"
        strokeWidth="1.5"
        strokeLinejoin="round"
        className="fill-none stroke-change"
      />
      <path
        d={dots}
        vectorEffect="non-scaling-stroke"
        strokeWidth="5"
        strokeLinecap="round"
        className="fill-none stroke-change"
      />
    </svg>
  );
}

const inTime = (value: number) => fill(words.time, { time: value.toLocaleString(LOCALE) });

function Test({ test }: { test: Release }) {
  const { runs, lines, more_lines: more } = test;
  const [pointed, setPointed] = useState<ReleaseRun | null>(null);
  const [first, last] = [runs[0], runs.at(-1)];
  const twice = (name: string) => lines.filter(({ names }) => names.at(-1) === name).length > 1;
  const lineName = (names: readonly string[]) => {
    const name = names.at(-1) ?? "";
    return twice(name) && names.length > 1 ? `${names[0]}: ${name}` : name;
  };
  if (!first || !last) return null;
  const title = fill(words.test, {
    users: counted(words.users, test.users),
    runs: counted(words.runs, runs.length),
    first: day(first.at),
    last: day(last.at),
  });
  return (
    <div className="flex flex-col gap-3">
      <h3 className="font-semibold">{title}</h3>
      {releaseSays(test, lineName).map((line) => (
        <p key={line} className="wrap-anywhere">
          {line}
        </p>
      ))}
      {/* oxlint-disable-next-line jsx-a11y/no-redundant-roles -- without its dots, Safari takes it for no list */}
      <ul role="list" aria-label={title} className="flex flex-col gap-2">
        {lines.map(({ names, medians }) => {
          const known = medians.filter((value) => value !== null);
          return (
            <li key={names.join("\n")} className="grid grid-cols-3 items-center gap-x-4">
              <span className="col-span-2 wrap-anywhere sm:col-span-1">{lineName(names)}</span>
              <span className="text-right sm:hidden">{inTime(known.at(-1) ?? 0)}</span>
              <div className="col-span-3 flex items-center gap-4 sm:col-span-2">
                <span className="hidden w-20 shrink-0 text-right sm:block">
                  {inTime(known.at(-1) ?? 0)}
                </span>
                <Line
                  medians={medians}
                  says={medians
                    .map((value) => (value === null ? words.gap : inTime(value)))
                    .join(", ")}
                />
              </div>
            </li>
          );
        })}
      </ul>
      {more > 0 ? <p className="text-sm text-ink-muted">{counted(words.moreLines, more)}</p> : null}
      <div className="grid grid-cols-3 gap-x-4">
        <div className="col-span-3 flex gap-4 sm:col-span-2 sm:col-start-2">
          <span className="hidden w-20 shrink-0 sm:block" />
          {/* oxlint-disable-next-line jsx-a11y/no-redundant-roles -- without its dots, Safari takes it for no list */}
          <ol role="list" aria-label={words.which} className="flex min-w-0 flex-1">
            {runs.map((run) => (
              <li key={run.id} className="min-w-0 flex-1 text-center text-xs">
                <Link
                  to="/runs/$run"
                  params={{ run: run.id }}
                  tabIndex={0}
                  aria-description={aboutRun(run)}
                  onPointerEnter={() => {
                    setPointed(run);
                  }}
                  onPointerLeave={() => {
                    setPointed(null);
                  }}
                  onFocus={() => {
                    setPointed(run);
                  }}
                  onBlur={() => {
                    setPointed(null);
                  }}
                  className="block rounded-s px-0.5 py-1 hover:bg-surface-raised"
                >
                  <span className="block text-ink-muted">{dayAndMonth(run.at)}</span>{" "}
                  <span className="block truncate underline decoration-border-control underline-offset-3">
                    {nameOf(run)}
                  </span>
                </Link>
              </li>
            ))}
          </ol>
        </div>
      </div>
      <p aria-hidden="true" className="min-h-10 text-sm wrap-anywhere text-ink-muted">
        {pointed ? aboutRun(pointed) : words.point}
      </p>
    </div>
  );
}

/** What gets slower step by step, although no single release says so. */
export function Releases({ project }: { project: string }) {
  const releases = useQuery(releasesQuery(project));
  const found = releases.data;
  return (
    <section aria-label={words.title} className={`flex flex-col gap-6 ${boxLook}`}>
      <h2 className="title text-xl">{words.title}</h2>
      {found ? (
        <>
          {found.tests.map((test) => (
            <Test key={test.runs.at(-1)?.id} test={test} />
          ))}
          {found.tests.length === 0 ? <p>{words.none}</p> : null}
          {found.left_out > 0 ? (
            <p className="text-sm text-ink-muted">{counted(words.leftOut, found.left_out)}</p>
          ) : null}
        </>
      ) : (
        <p>{releases.isError ? words.broken : words.loading}</p>
      )}
    </section>
  );
}
