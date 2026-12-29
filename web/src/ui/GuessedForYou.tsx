import { useMutation, useQueryClient } from "@tanstack/react-query";

import { api } from "../api";
import { browserZone } from "../api/forms";
import { runQuery } from "../api/queries";
import type { RunFile } from "../generated/RunFile";
import { fill, text } from "../text/en";
import { boxLook } from "./box";
import { Button } from "./Button";
import { List, ListRow } from "./List";
import { ErrorNotice } from "./Notice";

const words = text.guessed;

type Guess = {
  key: string;
  title: string;
  why: string;
  /** The other answer, and what choosing it changes. */
  other: string;
  settings: RunFile["settings"];
};

/** What a file didn't say, and how it was read. */
function guessesAbout({ id, name, settings, outcome, left_out, state }: RunFile): Guess[] {
  if (left_out || state !== "read") return [];
  if (outcome === null || outcome.kind === "jmx" || outcome.kind === "refused") return [];
  const here = browserZone();
  const guesses: Guess[] = [];
  // Metrics say it by themselves, or came with the timezone of whoever sent them.
  if (outcome.kind === "metrics") {
    const zone = settings.timezone ?? "UTC";
    if (outcome.without_zone && !(zone === "UTC" && here === "UTC")) {
      const other = zone === "UTC" ? here : null;
      guesses.push({
        key: `${id} zone`,
        title: zone === "UTC" ? fill(words.utc, { name }) : fill(words.zone, { name, zone }),
        why: words.noZone,
        other: other ? fill(words.useZone, { zone: other }) : words.useUtcInstead,
        settings: { ...settings, timezone: other },
      });
    }
  } else if (outcome.zone_guessed && here !== "UTC") {
    guesses.push({
      key: `${id} zone`,
      title: fill(words.utc, { name }),
      why: words.noZone,
      other: fill(words.useZone, { zone: here }),
      settings: { ...settings, timezone: here },
    });
  } else if (settings.timezone !== null) {
    guesses.push({
      key: `${id} zone`,
      title: fill(words.zone, { name, zone: settings.timezone }),
      // A log comes with the one of the browser.
      why: outcome.kind === "log" ? words.noZone : words.youSaidSo,
      other: words.useUtc,
      settings: { ...settings, timezone: null },
    });
  }
  // Without an answer, the dates themselves showed it, so it is certain.
  if (settings.date_order !== null) {
    const dayFirst = settings.date_order === "day_first";
    guesses.push({
      key: `${id} order`,
      title: fill(dayFirst ? words.dayFirst : words.monthFirst, { name }),
      why: words.youSaidSo,
      other: dayFirst ? words.useMonthFirst : words.useDayFirst,
      settings: { ...settings, date_order: dayFirst ? "month_first" : "day_first" },
    });
  }
  return guesses;
}

/** Answers the app found by itself. None of them has to be looked at. */
export function GuessedForYou({ files }: { files: readonly RunFile[] }) {
  const queries = useQueryClient();
  const change = useMutation({
    mutationFn: async ({ file, settings }: { file: RunFile; settings: RunFile["settings"] }) => {
      const { left_out, main_script } = file;
      await api.changeFile(file.id, { settings, left_out, main_script });
      await queries.invalidateQueries(runQuery(file.run));
    },
  });
  const guesses = files.flatMap((file) => guessesAbout(file).map((guess) => ({ file, guess })));
  if (guesses.length === 0) return null;
  return (
    <section aria-labelledby="guessed" className={`flex flex-col gap-2 ${boxLook}`}>
      <h2 id="guessed" className="title text-xl">
        {words.title}
      </h2>
      <p className="text-sm text-ink-muted">{words.optional}</p>
      <ErrorNotice error={change.error} />
      <List label={words.title}>
        {guesses.map(({ file, guess }) => (
          <ListRow
            key={guess.key}
            title={guess.title}
            detail={guess.why}
            end={
              <Button
                size="s"
                working={change.isPending}
                onClick={() => {
                  change.mutate({ file, settings: guess.settings });
                }}
              >
                {guess.other}
              </Button>
            }
          />
        ))}
      </List>
    </section>
  );
}
