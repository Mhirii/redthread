/* What an incident of a run is called and what it says, in the words of the cards. */
import { checkFailed } from "../board/look";
import type { AnalysisResult } from "../generated/analysis/AnalysisResult";
import type { Incident } from "../generated/analysis/Incident";
import type { SampleOf } from "../generated/analysis/SampleOf";
import type { Sign } from "../generated/analysis/Sign";
import { fill, text } from "../text/en";
import { amount } from "../text/size";
import { counted, hour } from "../text/when";
import { freeText } from "./against";
import { keyOf, namesIn, phaseNames } from "./readResult";
import type { Tone } from "./RunChart";

const cards = text.incidents;
const words = text.results.incidents;
const LONGEST_NAME = 48;

type Trouble = "fails" | "slow" | "fewer";

function troubleOf({ measure }: Sign): Trouble {
  if (measure === "errors") return "fails";
  if (measure === "throughput") return "fewer";
  return "limit" in measure && "error_rate" in measure.limit ? "fails" : "slow";
}

/** Without the number in front, as on the cards, and never longer than a line. */
export function shortName(name: string): string {
  const plain = name.replace(/^[a-z]{0,3}\d+[_.\s-]+(?=\S)/iu, "");
  return plain.length > LONGEST_NAME ? `${plain.slice(0, LONGEST_NAME - 1).trimEnd()}…` : plain;
}

/** The user action around it, or the thing itself: it says more than one of its requests. */
export function subjectOf(of: SampleOf, elements: AnalysisResult["elements"]): SampleOf {
  if (!("element" in of)) return of;
  const at = elements.findIndex(({ id }) => id === of.element);
  const names = elements[at]?.names ?? [];
  // Each element comes after what it is in.
  const around = elements
    .slice(0, at + 1)
    .findLast(
      (one) => one.is_transaction && one.names.every((name, level) => name === names[level]),
    );
  return around ? { element: around.id } : of;
}

const signalOf = ({ measure }: Sign) => {
  if (typeof measure !== "string") return "limit" in measure ? "sla" : "latency";
  return measure;
};

/** The sign that names it, as on its card, and what else has the same trouble. */
export function namingOf({ signs, signal }: Incident, { elements }: AnalysisResult) {
  const main = signs.find((sign) => signalOf(sign) === signal) ?? signs[0];
  if (!main) return null;
  const trouble = troubleOf(main);
  const same = signs.filter((sign) => troubleOf(sign) === trouble);
  const subjects = new Set(same.map(({ of }) => keyOf(subjectOf(of, elements))));
  return { main, trouble, subject: subjectOf(main.of, elements), others: subjects.size - 1 };
}

type Window = Incident["window"];
const isSame = (one: Window, other: Window) => one.start === other.start && one.end === other.end;

/** The number on its card: a broken limit about the same thing goes before the main sign. */
function shownOf({ signs, window }: Incident, main: Sign): Sign {
  // The value of the whole test doesn't belong to a shorter time.
  const isLonger = (sign: Sign) => sign.whole_test && !isSame(sign.window, window);
  const same = signs.filter(
    (sign) =>
      keyOf(sign.of) === keyOf(main.of) && troubleOf(sign) === troubleOf(main) && !isLonger(sign),
  );
  const broken = same.find(({ measure }) => typeof measure !== "string" && "limit" in measure);
  return broken ?? (isLonger(main) ? same[0] : null) ?? main;
}

function measureOf({ measure, normal }: Sign): string {
  const usual = (name: string) => fill(words.usual, { name, value: freeText(normal) });
  const percentile = (percent: number) => fill(cards.percentile, { percent: String(percent) });
  if (measure === "errors") return usual(cards.errorRate);
  if (measure === "throughput") return usual(cards.throughput);
  if ("percentile" in measure) return usual(percentile(measure.percentile));
  const { limit } = measure;
  const allowed = (name: string) => fill(words.allowed, { name, value: freeText(normal) });
  if ("average" in limit) return allowed(cards.average);
  if ("error_rate" in limit) return allowed(cards.errorRate);
  return allowed(percentile(limit.percentile[0]));
}

export type IncidentLook = {
  id: string;
  /** From 1, the most important first. */
  number: number;
  title: string;
  /** When, where, what it ended with, and what failed later. */
  detail: string;
  worst: string;
  /** What was measured, and what is allowed or usual. */
  measure: string;
  tone: Tone;
  window: { start: number; end: number };
};

const TITLES = {
  fails: [cards.fails, cards.moreFail],
  slow: [cards.slow, cards.moreSlow],
  fewer: [cards.fewer, cards.moreFewer],
} as const;
const TONES: Record<Trouble, Tone> = { fails: "cause", slow: "symptom", fewer: "muted" };

/** JMeter puts the same words before the name and the message of a failure of its own. */
const OWN = "Non HTTP response code: ";
const failureName = ({ code, message }: { code: string; message: string }) =>
  code.startsWith(OWN)
    ? (code.split(".").at(-1) ?? code).replace(OWN, "")
    : (checkFailed({ code, message }) ?? [code, message].filter(Boolean).join(" "));

function detailOf(incident: Incident, main: Sign, result: AnalysisResult): string {
  const phases = phaseNames(result.phases).map(({ short }) => short);
  const { window, codes, began } = incident;
  const where = incident.phases.map((at) => phases[at] ?? "").join(", ");
  const when =
    main.whole_test && isSame(main.window, window)
      ? words.wholeTest
      : fill(words.when, { start: hour(window.start), end: hour(window.end), phases: where });
  const first = began ?? codes.find(({ is_consequence: later, code }) => !later && code !== "");
  const code = first ? failureName(first) : "";
  if (began) {
    const line = fill(counted(words.began, began.failures), {
      request: shortName(namesIn(result)({ element: began.request })),
      code: code ? fill(words.with, { code }) : "",
      later: counted(words.later, began.later),
    });
    return `${when} ${line}`;
  }
  return first && code
    ? `${when} ${fill(words.code, { count: amount(first.failures), code })}`
    : when;
}

/** Every incident of a run that was judged, the most important first. */
export function incidentsOf(result: AnalysisResult): IncidentLook[] {
  const nameOf = namesIn(result);
  return (result.judged?.detected.incidents ?? []).flatMap((incident, at) => {
    const naming = namingOf(incident, result);
    if (!naming) return [];
    const { main, trouble, subject, others } = naming;
    const [one, many] = TITLES[trouble];
    const shown = shownOf(incident, main);
    return [
      {
        id: `${incident.signal} ${incident.window.start} ${keyOf(main.of)}`,
        number: at + 1,
        title: fill(others > 0 ? many : one, {
          name: shortName(nameOf(subject)),
          count: amount(others),
        }),
        detail: detailOf(incident, main, result),
        worst: freeText(shown.worst),
        measure: measureOf(shown),
        tone: TONES[trouble],
        window: incident.window,
      },
    ];
  });
}
