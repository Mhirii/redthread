/* How much load a run showed that the application takes. Only what the server measured. */
import type { AnalysisResult } from "../generated/analysis/AnalysisResult";
import type { Broke } from "../generated/analysis/Broke";
import type { Capacity } from "../generated/analysis/Capacity";
import type { HeldLoad } from "../generated/analysis/HeldLoad";
import type { RunFile } from "../generated/RunFile";
import { fill, LOCALE, text } from "../text/en";
import { counted } from "../text/when";
import { shortName } from "./incident";
import { namesIn } from "./readResult";
import { listed } from "./runSays";
import { loadGeneratorDecides } from "./trustOf";

const words = text.results.capacity;
/** Per second. From here on, a part of a request says nothing. */
const MANY = 10;

/** The result doesn't know what the log of the load generator says. */
function capacityOf(result: AnalysisResult, files: readonly RunFile[]): Capacity | null {
  if (!result.capacity) return null;
  return loadGeneratorDecides(result, files)
    ? { type: "unknown", why: "load_generator" }
    : result.capacity;
}

const usersOf = (count: number) => counted(words.users, count);

function loadOf({ users: count, throughput }: HeldLoad): string {
  const users = usersOf(count);
  if (throughput === null) return users;
  const each = throughput / 1_000;
  const digits = { maximumFractionDigits: each < MANY ? 1 : 0 };
  return fill(words.load, { users, rate: each.toLocaleString(LOCALE, digits) });
}

const unchecked = ({ unchecked: count }: HeldLoad) =>
  count > 0 ? counted(words.unchecked, count) : null;
const again = (users: number | null) =>
  users === null ? null : fill(words.again, { users: usersOf(users) });

function saysOf(capacity: Capacity, nameOf: ReturnType<typeof namesIn>): (string | null)[] {
  const what = ({ how, of }: Broke) => {
    const { one, many } = words.what[how];
    return fill(of.length === 1 ? one : many, {
      names: listed(of.map((each) => shortName(nameOf(each)))),
    });
  };
  switch (capacity.type) {
    case "up_to": {
      const { kept, broke } = capacity;
      return [
        fill(words.upTo, { load: loadOf(kept) }),
        unchecked(kept),
        fill(words.broke, { users: usersOf(broke.users), what: what(broke) }),
        again(capacity.kept_again),
      ];
    }
    case "at_least": {
      const line = capacity.is_highest ? words.highest : words.judged;
      return [fill(line, { load: loadOf(capacity.kept) }), unchecked(capacity.kept)];
    }
    case "not_at": {
      const { broke, is_lowest: isLowest } = capacity;
      return [
        fill(words.notAt, { users: usersOf(broke.users), what: what(broke) }),
        isLowest ? words.lowest : null,
        again(capacity.kept_again),
      ];
    }
    case "without_limits":
      return [fill(words.noLimits, { load: loadOf(capacity.highest) })];
    default:
      return [fill(words.unknown, { why: words.why[capacity.why] })];
  }
}

/** From where on more users only waited, when that is no more than the answer. */
function waitedFrom(capacity: Capacity, { clues }: AnalysisResult): string | null {
  if (!("kept" in capacity)) return null;
  const { users } = capacity.kept;
  const limit = clues.find(({ seen }) => seen.type === "hidden_limit" && seen.users <= users)?.seen;
  return limit?.type === "hidden_limit"
    ? fill(words.waited, { users: usersOf(limit.users) })
    : null;
}

/** Null for an older result, which is worked out again soon. */
export function capacitySays(result: AnalysisResult, files: readonly RunFile[]): string | null {
  const capacity = capacityOf(result, files);
  if (!capacity) return null;
  const says = [...saysOf(capacity, namesIn(result)), waitedFrom(capacity, result)];
  return says.filter((line) => line !== null).join(" ");
}

/** For the table. Null when nobody can say. */
export function capacityInShort(result: AnalysisResult, files: readonly RunFile[]): string | null {
  const capacity = capacityOf(result, files);
  switch (capacity?.type) {
    case "up_to":
      return fill(words.table.upTo, { users: usersOf(capacity.kept.users) });
    case "at_least":
      return fill(words.table.atLeast, { users: usersOf(capacity.kept.users) });
    case "not_at":
      return fill(words.table.notAt, { users: usersOf(capacity.broke.users) });
    default:
      return null;
  }
}
