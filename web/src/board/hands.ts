/* Which cards a stack fans out into. More than ten would be slivers that nobody can read. */
import type { AnalysisResult } from "../generated/analysis/AnalysisResult";
import { subjectOf } from "../ui/incident";
import type { Detail } from "./detail";

export const MOST_CARDS = 10;
/** Files get so many places when something failed too, or more when that needs fewer. */
const FILES = 6;

type Elements = AnalysisResult["elements"];
type Row = Detail["failed"][number];

/** One that failed, or a user action for several of its requests. */
export type Stand = Row & {
  /** How many requests it stands for. Only a user action has it. */
  requests?: number;
  /** Those of the table that it stands for. The first one is where it leads to. */
  rows: Row[];
};

/** A part of the opened card that a list goes on in. */
export type Rest = "files" | "failed";

export type Dealt = {
  files: Detail["files"];
  failed: Stand[];
  /** What has no card of its own, and where it stands. */
  rest: { count: number; at: Rest } | null;
};

/** The most failures first, then what never ran the most. */
const worstFirst = <One extends Row>(failed: readonly One[]): One[] =>
  failed.toSorted(
    (one, other) => other.count - one.count || (other.skipped ?? 0) - (one.skipped ?? 0),
  );

const sum = (rows: readonly Row[], of: (row: Row) => number) =>
  rows.reduce((total, row) => total + of(row), 0);

const byItself = (row: Row): Stand => Object.assign({ rows: [row] }, row);

/** Several requests of one user action become one. Its own row is the same failures once more. */
function grouped(failed: Detail["failed"], elements: Elements): Stand[] {
  const around = ({ id }: Row) => {
    const subject = subjectOf({ element: id }, elements);
    return "element" in subject ? subject.element : id;
  };
  const inside = Map.groupBy(
    failed.filter((row) => around(row) !== row.id),
    around,
  );
  const groups = [...inside].flatMap(([id, requests]): Stand[] => {
    if (requests.length < 2) return [];
    const own = failed.filter((row) => row.id === id);
    return [
      {
        id,
        name: elements.find((one) => one.id === id)?.names.at(-1) ?? "",
        count: sum(requests, ({ count }) => count),
        skipped: sum(requests, ({ skipped = 0 }) => skipped),
        requests: requests.length,
        rows: [...own, ...worstFirst(requests)],
      },
    ];
  });
  const taken = new Set(groups.flatMap(({ rows }) => rows));
  const alone = failed.filter((row) => !taken.has(row)).map(byItself);
  return worstFirst([...groups, ...alone]);
}

/** The rows of the table, in the order of the fan. A short list stays as it is. */
export function inOrder(failed: Detail["failed"], elements: Elements): Detail["failed"] {
  if (failed.length <= MOST_CARDS) return failed;
  return grouped(failed, elements).flatMap(({ rows }) => rows);
}

export function dealt(
  { files, failed }: Pick<Detail, "files" | "failed">,
  elements: Elements,
): Dealt {
  const all = files.length + failed.length;
  if (all <= MOST_CARDS) {
    return { files, failed: failed.map(byItself), rest: null };
  }
  const stands = grouped(failed, elements);
  // Groups can make it few enough.
  if (files.length + stands.length <= MOST_CARDS) return { files, failed: stands, rest: null };
  const places = MOST_CARDS - 1;
  const most = stands.length === 0 ? places : Math.max(FILES, places - stands.length);
  const shownFiles = files.slice(0, most);
  const shown = stands.slice(0, places - shownFiles.length);
  const seen = shownFiles.length + shown.reduce((total, { rows }) => total + rows.length, 0);
  return {
    files: shownFiles,
    failed: shown,
    rest: { count: all - seen, at: stands.length > shown.length ? "failed" : "files" },
  };
}
