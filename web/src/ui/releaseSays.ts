/* What gets slower from release to release. It never says why. */
import type { Release } from "../generated/analysis/Release";
import { fill, LOCALE, text } from "../text/en";
import { counted, day } from "../text/when";

const words = text.campaigns.releases;

const rest = (one: { has_new_script: boolean; is_noise_known: boolean }) => [
  ...(one.has_new_script ? [words.changed] : []),
  ...(one.is_noise_known ? [] : [words.noise]),
];

/** `nameOf` takes the names from the thread group down. */
export function releaseSays(
  { slower, more_slower: more, nearly_all: all }: Release,
  nameOf: (names: readonly string[]) => string,
): string[] {
  if (all) {
    const says = fill(words.nearlyAll, { percent: String(all.percent), since: day(all.since) });
    return [[says, ...rest(all)].join(" ")];
  }
  if (slower.length === 0) return [];
  const says = slower.map((one) => {
    const times = one.medians.map((value) => value.toLocaleString(LOCALE)).join(", ");
    const line = fill(words.slower, {
      name: nameOf(one.names),
      times,
      percent: String(one.percent),
      since: day(one.since),
    });
    return [line, ...rest(one)].join(" ");
  });
  return [...says, ...(more > 0 ? [counted(words.moreSlower, more)] : []), words.small];
}
