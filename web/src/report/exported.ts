import type { Compared, ResultRow, RunReport, Version, Written } from "../api/report";
import { fill, text } from "../text/en";
import { amount } from "../text/size";
import { counted, day, dayAndMonth } from "../text/when";

const words = text.report.export;
const { results } = text.report;

export type Length = "every" | "few";

/** Every run, or those that the report compares, or the one that broke the most limits. */
export function runsFor({ runs, compared }: Written, length: Length): RunReport[] {
  if (length === "every") return runs;
  if (compared) return runs.filter(({ name }) => compared.names.includes(name));
  const most = Math.max(...runs.map(({ over }) => over ?? 0));
  return runs.filter(({ over }) => (over ?? 0) === most).slice(0, 1);
}

export const said = ({ sentences }: Written, id: string) => sentences[id]?.text ?? "";
/** Where the results of a run start in the list of sentences. */
export const placeOf = ({ runs }: Written, run: RunReport, view: number) =>
  `${runs.indexOf(run)}.${view}`;

export const seconds = (millis: number | null) =>
  millis === null ? results.none : (millis / 1000).toFixed(2);

export const verdictOf = ({ over }: RunReport) => ((over ?? 0) > 0 ? words.notMet : words.clean);
export const scenarioName = (scenario: string | null, view: number) =>
  scenario === null ? results.all : fill(words.numbered, { number: String(view), name: scenario });

/** What the results come to: each finding, and each limit that nothing explains. */
export function conclusionsOf(written: Written) {
  const [run] = runsFor(written, "few").slice(-1);
  const rows = run?.views[0]?.rows ?? [];
  const found = written.findings.map(({ card, title, says }) => ({
    id: card,
    title,
    detail: said(written, says.at(-1) ?? ""),
  }));
  const open = written.unexplained.flatMap((name) => {
    const row = rows.find((one) => one.name === name);
    if (!row || !run) return [];
    const limit = row.broken.includes("p90") ? "p90" : (row.broken[0] ?? "p90");
    const value = limit === "failed" ? (row.failed * 100).toFixed(1) : seconds(row[limit]);
    const detail = fill(words.broke[limit], { value, run: run.name });
    return [{ id: name, title: fill(words.over, { name }), detail }];
  });
  return [...found, ...open];
}

export const comparedTitle = ({ fixed }: Compared) =>
  fixed ? text.report.compared.title : text.report.compared.neutral;

const row = (cells: readonly string[]) => `| ${cells.join(" | ")} |`;
const strongIf = (cell: string, isStrong: boolean) => (isStrong ? `**${cell}**` : cell);

function tableOf(first: string, rows: readonly ResultRow[]) {
  const { failed, requests, average, p90 } = results;
  return [
    row([first, failed, requests, average, p90]),
    row(["---", "---:", "---:", "---:", "---:"]),
    ...rows.map((one) =>
      row([
        one.name,
        strongIf(`${(one.failed * 100).toFixed(1)}%`, one.broken.includes("failed")),
        amount(one.requests),
        strongIf(seconds(one.average), one.broken.includes("average")),
        strongIf(seconds(one.p90), one.broken.includes("p90")),
      ]),
    ),
  ].join("\n");
}

function runText(written: Written, run: RunReport) {
  const number = written.runs.indexOf(run) + 1;
  const parts = run.views.flatMap((view, index) => {
    const place = placeOf(written, run, index);
    const file = `files/run-${number}${index > 0 ? `-scenario-${index}` : ""}.png`;
    return [
      ...(view.scenario === null ? [] : [`#### ${view.scenario}`]),
      view.ran,
      `![${words.picture}](${file})`,
      ...view.observed.map((_, seen) => said(written, `${place}.seen.${seen}`)),
      tableOf(view.scenario === null ? results.action : results.step, view.rows),
      said(written, `${place}.verdict`),
    ];
  });
  return [`### ${run.name}`, ...parts];
}

/** The report as it goes into the zip, beside its pictures and tables. */
export function markdownOf(written: Written, length: Length, version: Version): string {
  const { title, from, to, runs, lead, stats, summary, how, compared, findings, fixes } = written;
  const { parts, about, tests } = text.report;
  const head = {
    tests: counted(tests, runs.length),
    from: dayAndMonth(from ?? 0),
    to: day(to ?? 0),
    version: "",
  };
  // Only the team needs to be told which one it has.
  const which = version === "internal" ? text.report.version : "";
  const scenarios = how.scenarios.map(({ name, steps, share }) =>
    row([name, amount(steps), `${Math.round(share * 100)}%`]),
  );
  const { scenario, steps, share } = text.report.how;
  return [
    `# ${title}`,
    `${fill(about, head)}${which}`.trim(),
    `## ${parts.summary}`,
    `**${said(written, lead)}**`,
    stats.map(({ value, name }) => `- ${value}: ${name}`).join("\n"),
    ...summary.map((id) => said(written, id)),
    `## ${parts.how}`,
    ...how.says.map((id) => said(written, id)),
    [row([scenario, steps, share]), row(["---", "---:", "---:"]), ...scenarios].join("\n"),
    ...how.limits.map((id) => said(written, id)),
    `## ${parts.results}`,
    ...runsFor(written, length).flatMap((run) => runText(written, run)),
    ...(compared
      ? [
          `### ${comparedTitle(compared)}`,
          [
            row([text.report.compared.what, ...compared.names]),
            row(["---", "---:", "---:"]),
            ...compared.rows.map(({ name, before, after }) => row([name, before, after])),
          ].join("\n"),
          ...(compared.says ? [said(written, compared.says)] : []),
        ]
      : []),
    // A part without anything in it would say that something is kept back.
    ...(findings.length > 0 ? [`## ${parts.findings}`] : []),
    ...findings.flatMap((finding, index) =>
      [`### ${index + 1}. ${finding.title}`].concat(finding.says.map((id) => said(written, id))),
    ),
    ...(fixes.length > 0 ? [`## ${parts.fixes}`] : []),
    fixes
      .map(({ title: name, says }, index) =>
        `${index + 1}. **${name}** ${says.map((id) => said(written, id)).join(" ")}`.trim(),
      )
      .join("\n"),
  ]
    .filter(Boolean)
    .join("\n\n");
}
