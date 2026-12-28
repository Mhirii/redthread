/* Every slide of an export, in the order of `docs/report.md`. */
import type { ReactNode } from "react";

import type { CampaignBoard } from "../api/board";
import type { Report, RunReport, View, Written } from "../api/report";
import { filesOf } from "../board/detail";
import { FileDrawing } from "../board/EvidenceFile";
import { fill, text } from "../text/en";
import { amount } from "../text/size";
import { counted, day, dayAndMonth } from "../text/when";
import { LineWork } from "../ui/LineWork";
import {
  comparedTitle,
  conclusionsOf,
  type Length,
  placeOf,
  runsFor,
  said,
  scenarioName,
  seconds,
  verdictOf,
} from "./exported";
import { ViewChart } from "./Results";

const words = text.report.export;
const { results, compared: comparing } = text.report;
/** More rows than this need smaller letters. */
const TIGHT = 8;

export type SlideLook = { id: string; name: string; body: ReactNode };
/** What every slide with a dark side shows: the drawing of the test. */
type Spokes = readonly number[];

function Art({ spokes }: { spokes: Spokes }) {
  return (
    <>
      <div className="slide-art">
        <LineWork spokes={spokes} look="" />
      </div>
      <svg aria-hidden="true" viewBox="0 0 156 156" className="slide-arc">
        <path d="M70 0H156A156 156 0 0 1 0 156V70A70 70 0 0 0 70 0Z" />
      </svg>
    </>
  );
}

const Logo = () => <div className="slide-logo">{words.logo}</div>;

function Section({ number, title, spokes }: { number: number; title: string; spokes: Spokes }) {
  return (
    <div className="slide slide-dark">
      <Logo />
      <p className="slide-title">{title}</p>
      <Art spokes={spokes} />
      <div className="slide-number">{twoDigits(number)}</div>
    </div>
  );
}

const twoDigits = (number: number) => String(number).padStart(2, "0");

type SheetProps = { title: string; under?: string; source?: string; children: ReactNode };

/** A white slide under a dark band. */
function Sheet({ title, under, source, children }: SheetProps) {
  return (
    <div className="slide">
      <div className="slide-head">
        <span>{title}</span>
        {under ? <span>{under}</span> : null}
      </div>
      <div className="slide-body">{children}</div>
      <div className="slide-foot">{source ? fill(words.source, { source }) : null}</div>
    </div>
  );
}

function Summary({ written }: { written: Written }) {
  const { lead, stats, summary } = written;
  return (
    <Sheet title={words.sheets.summary}>
      <p className="slide-lead">{said(written, lead)}</p>
      <p className="slide-part">{words.inNumbers}</p>
      <div className="slide-stats">
        {stats.map(({ value, name }) => (
          <div key={name}>
            <div className="slide-large-value">{value}</div>
            {name}
          </div>
        ))}
      </div>
      {summary.map((id) => (
        <p key={id} className="slide-quiet mb-2">
          {said(written, id)}
        </p>
      ))}
    </Sheet>
  );
}

function Design({ written }: { written: Written }) {
  const { how } = written;
  return (
    <Sheet title={words.sheets.design}>
      <div className="slide-halves slide-dense">
        <div>
          <p className="slide-part">{words.scenarios}</p>
          {how.scenarios.map(({ name, steps }, index) => (
            <div key={name} className="slide-row">
              <b>{fill(words.short, { number: String(index + 1) })}</b>
              <span>{name}</span>
              <span>{counted(words.steps, steps)}</span>
            </div>
          ))}
        </div>
        <div>
          <p className="slide-part">{words.limits}</p>
          <p className="mb-3">{how.limits.map((id) => said(written, id)).join(" ")}</p>
          <p className="slide-quiet">{how.says.map((id) => said(written, id)).join(" ")}</p>
        </div>
      </div>
    </Sheet>
  );
}

function Overview({ written: { runs, from, to } }: { written: Written }) {
  const line = {
    tests: counted(text.report.tests, runs.length),
    from: dayAndMonth(from ?? 0),
    to: day(to ?? 0),
  };
  return (
    <Sheet title={words.sheets.overview}>
      <p>{fill(words.ran, line)}</p>
      <div className="slide-line">
        {runs.map((run) => (
          <div key={run.id} data-over={(run.over ?? 0) > 0 ? "" : undefined}>
            <b>{run.name}</b>
            {dayAndMonth(run.start)}
            <br />
            {run.load}
            <p>{verdictOf(run)}</p>
          </div>
        ))}
      </div>
    </Sheet>
  );
}

function Divider({ written: { runs }, run }: { written: Written; run: RunReport }) {
  return (
    <Sheet title={words.sheets.results}>
      <div className="slide-runs">
        {runs.map(({ id, name }) => (
          <div key={id} aria-current={id === run.id ? "true" : undefined}>
            {name}
          </div>
        ))}
      </div>
      <div className="slide-count">
        <b>{twoDigits(runs.indexOf(run) + 1)}</b>
        <p className="slide-quiet mb-5">{counted(words.of, runs.length)}</p>
        <p className="font-semibold">{`${run.load}, ${day(run.start)}`}</p>
        {verdictOf(run)}
      </div>
    </Sheet>
  );
}

function Points({ lines }: { lines: readonly string[] }) {
  return (
    <ul className="slide-points">
      {lines.filter(Boolean).map((line) => (
        <li key={line}>{line}</li>
      ))}
    </ul>
  );
}

function ResultTable({ view }: { view: View }) {
  const columns = [
    view.scenario === null ? results.action : results.step,
    words.columns.failed,
    words.columns.hits,
    words.columns.average,
    words.columns.p90,
    words.columns.p95,
    words.columns.p99,
  ];
  return (
    <table>
      <thead>
        <tr>
          {columns.map((name) => (
            <th key={name} scope="col">
              {name}
            </th>
          ))}
        </tr>
      </thead>
      <tbody>
        {view.rows.map(({ name, failed, requests, average, p90, p95, p99, broken }) => {
          const over = (limit: (typeof broken)[number]) =>
            broken.includes(limit) ? "" : undefined;
          return (
            <tr key={name}>
              <th scope="row">{name}</th>
              <td data-over={over("failed")}>{(failed * 100).toFixed(2)}</td>
              <td>{amount(requests)}</td>
              <td data-over={over("average")}>{seconds(average)}</td>
              <td data-over={over("p90")}>{seconds(p90)}</td>
              <td>{seconds(p95)}</td>
              <td>{seconds(p99)}</td>
            </tr>
          );
        })}
      </tbody>
    </table>
  );
}

function resultsOf(written: Written, run: RunReport): SlideLook[] {
  const title = fill(words.sheets.run, { run: run.name });
  const source = fill(words.measured, { run: run.name, day: day(run.start) });
  return run.views.flatMap((view, index) => {
    const place = placeOf(written, run, index);
    const under = scenarioName(view.scenario, index);
    const name = view.scenario === null ? run.name : `${run.name}, ${under}`;
    const seen = view.observed.map((_, at) => said(written, `${place}.seen.${at}`));
    return [
      {
        id: `${place}.chart`,
        name: fill(words.names.chart, { name }),
        body: (
          <Sheet title={title} under={under} source={source}>
            <ViewChart run={run} view={view} still />
            <Points lines={[view.ran, ...seen]} />
          </Sheet>
        ),
      },
      {
        id: `${place}.table`,
        name: fill(words.names.table, { name }),
        body: (
          <Sheet title={title} under={under} source={source}>
            <div className={view.rows.length > TIGHT ? "slide-tight" : ""}>
              <ResultTable view={view} />
            </div>
            <Points lines={[said(written, `${place}.verdict`)]} />
          </Sheet>
        ),
      },
    ];
  });
}

function Compared({ written }: { written: Written }) {
  const { compared } = written;
  if (!compared) return null;
  return (
    <Sheet title={comparedTitle(compared)}>
      <table>
        <thead>
          <tr>
            {[comparing.what, ...compared.names].map((name) => (
              <th key={name} scope="col">
                {name}
              </th>
            ))}
          </tr>
        </thead>
        <tbody>
          {compared.rows.map(({ name, before, after }) => (
            <tr key={name}>
              <th scope="row">{name}</th>
              <td>{before}</td>
              <td>{after}</td>
            </tr>
          ))}
        </tbody>
      </table>
      <Points lines={[compared.says ? said(written, compared.says) : ""]} />
    </Sheet>
  );
}

/** Numbered lines, each with something to say about it. */
function Numbered({ lines }: { lines: readonly { id: string; name: string; end?: string }[] }) {
  return (
    <div className={lines.length > 6 ? "slide-dense" : ""}>
      {lines.map(({ id, name, end }, index) => (
        <div key={id} className="slide-row">
          <span className="slide-dot">{index + 1}</span>
          <span>{name}</span>
          {end ? <span>{end}</span> : null}
        </div>
      ))}
    </div>
  );
}

function observationsOf(campaign: CampaignBoard, written: Written): SlideLook[] {
  const { findings } = written;
  return findings.map((finding, index) => {
    const place = { number: String(index + 1), all: String(findings.length) };
    const [first] = finding.files;
    const file = first ? filesOf(campaign, first.card).find(({ id }) => id === first.file) : null;
    const points = <Points lines={finding.says.map((id) => said(written, id))} />;
    return {
      id: finding.card,
      name: fill(words.names.observation, place),
      body: (
        <Sheet title={fill(words.sheets.observation, place)} under={finding.title}>
          {file ? (
            <div className="slide-proof">
              <div>
                <div className="slide-picture">
                  <FileDrawing file={file} />
                </div>
                <p className="slide-quiet mt-2">{file.body || file.title}</p>
              </div>
              {points}
            </div>
          ) : (
            points
          )}
        </Sheet>
      ),
    };
  });
}

/** More than this doesn't fit. */
const ON_ONE = 4;

function conclusionSlides(written: Written): SlideLook[] {
  const all = conclusionsOf(written);
  const pages = Math.max(1, Math.ceil(all.length / ON_ONE));
  return Array.from({ length: pages }, (_, page) => {
    const from = page * ON_ONE;
    const place = { name: words.names.conclusion, number: String(page + 1), all: String(pages) };
    const name = pages > 1 ? fill(words.sheets.part, place) : words.names.conclusion;
    const body = (
      <Sheet title={name}>
        {page === 0 ? <p className="slide-lead">{said(written, written.lead)}</p> : null}
        <div className="slide-dense">
          {all.slice(from, from + ON_ONE).map(({ id, title, detail }, index) => (
            <div key={id} className="slide-row">
              <b>{from + index + 1}</b>
              <div>
                <p className="font-semibold">{title}</p>
                <p className="slide-quiet">{detail}</p>
              </div>
            </div>
          ))}
        </div>
      </Sheet>
    );
    return { id: page === 0 ? "conclusion" : `conclusion-${page + 1}`, name, body };
  });
}

const sheet = (id: string, name: string, body: ReactNode): SlideLook => ({ id, name, body });

/** `campaign` holds only what this version may show. */
export function slidesOf(campaign: CampaignBoard, report: Report, length: Length): SlideLook[] {
  const { written, spokes } = report;
  if (!written) return [];
  const { sections, names } = words;
  const { findings, fixes } = written;
  const parts = [sections.summary, sections.design, sections.results, sections.conclusion];
  const section = (number: number): SlideLook => {
    const title = parts[number - 1] ?? "";
    const body = <Section number={number} title={title} spokes={spokes} />;
    return { id: `section-${number}`, name: title, body };
  };
  return [
    sheet(
      "title",
      names.title,
      <div className="slide slide-dark slide-cover">
        <Logo />
        <p className="slide-title">{written.title}</p>
        <div className="slide-client">{words.clientLogo}</div>
        <Art spokes={spokes} />
      </div>,
    ),
    sheet(
      "content",
      names.content,
      <div className="slide slide-content">
        <div className="slide-spine">
          <span>{names.content}</span>
        </div>
        <Logo />
        <ol>
          {parts.map((name, index) => (
            <li key={name}>
              {fill(text.report.numbered, { number: String(index + 1), title: name })}
            </li>
          ))}
        </ol>
      </div>,
    ),
    section(1),
    sheet("summary", names.summary, <Summary written={written} />),
    section(2),
    sheet("design", names.design, <Design written={written} />),
    section(3),
    sheet("overview", names.overview, <Overview written={written} />),
    ...runsFor(written, length).flatMap((run) => {
      const all = resultsOf(written, run);
      const divider = <Divider written={written} run={run} />;
      return length === "every" ? [sheet(`run-${run.id}`, run.name, divider)].concat(all) : all;
    }),
    ...(written.compared
      ? [sheet("compared", comparedTitle(written.compared), <Compared written={written} />)]
      : []),
    ...(findings.length > 0
      ? [
          sheet(
            "observations",
            names.observations,
            <Sheet title={names.observations}>
              <Numbered lines={findings.map(({ card, title }) => ({ id: card, name: title }))} />
            </Sheet>,
          ),
        ]
      : []),
    ...observationsOf(campaign, written),
    section(4),
    ...conclusionSlides(written),
    ...(fixes.length > 0
      ? [
          sheet(
            "fixes",
            text.report.parts.fixes,
            <Sheet title={text.report.parts.fixes}>
              <Numbered
                lines={fixes.map(({ card, title, status, effort }) => ({
                  id: card,
                  name: title,
                  end: status === "open" ? effort : text.report.fixes[status],
                }))}
              />
            </Sheet>,
          ),
        ]
      : []),
    sheet(
      "thanks",
      names.thanks,
      <div className="slide slide-dark">
        <Logo />
        <p className="slide-thanks">{names.thanks}</p>
        <Art spokes={spokes} />
      </div>,
    ),
  ];
}
