/* Which cards a stack fans out into. More than ten would be slivers that nobody can read. */
import type { Detail } from "./detail";

export const MOST_CARDS = 10;
/** Files get so many places when something failed too, or more when that needs fewer. */
const FILES = 6;

/** A part of the opened card that a list goes on in. */
export type Rest = "files" | "failed";

export type Dealt = Pick<Detail, "files" | "failed"> & {
  /** What has no card of its own, and where it stands. */
  rest: { count: number; at: Rest } | null;
};

/** The most failures first, then what never ran the most. */
export const worstFirst = (failed: Detail["failed"]): Detail["failed"] =>
  failed.toSorted(
    (one, other) => other.count - one.count || (other.skipped ?? 0) - (one.skipped ?? 0),
  );

export function dealt({ files, failed }: Pick<Detail, "files" | "failed">): Dealt {
  const all = files.length + failed.length;
  if (all <= MOST_CARDS) return { files, failed, rest: null };
  const places = MOST_CARDS - 1;
  const most = failed.length === 0 ? places : Math.max(FILES, places - failed.length);
  const shownFiles = files.slice(0, most);
  const shownFailed = worstFirst(failed).slice(0, places - shownFiles.length);
  return {
    files: shownFiles,
    failed: shownFailed,
    rest: { count: all - places, at: failed.length > shownFailed.length ? "failed" : "files" },
  };
}
