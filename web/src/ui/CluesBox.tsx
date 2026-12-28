import type { Clue } from "../generated/analysis/Clue";
import type { Seen } from "../generated/analysis/Seen";
import { fill, text } from "../text/en";
import { amount } from "../text/size";
import { boxLook } from "./box";
import { List, ListRow } from "./List";

const words = text.results.clues;
const { sure } = text.board.panel.history;

/** Small numbers keep one digit after the point. */
function perSecond(thousandths: number): string {
  const count = thousandths / 1000;
  return amount(count < 10 ? Math.round(count * 10) / 10 : Math.round(count));
}

function sentencesOf(seen: Seen) {
  const { title, detail, against } = words.hiddenLimit;
  return {
    title: fill(title, { count: perSecond(seen.throughput), users: amount(seen.users) }),
    detail: fill(detail, { users: amount(seen.most_users) }),
    against,
  };
}

/** What stands out in a run without anyone asking. Without anything, there is no box. */
export function CluesBox({ clues }: { clues: readonly Clue[] }) {
  if (clues.length === 0) return null;
  return (
    <section aria-labelledby="clues" className={`flex flex-col gap-2 ${boxLook}`}>
      <h2 id="clues" className="title text-xl">
        {words.title}
      </h2>
      <List label={words.title}>
        {clues.map(({ seen, confidence }) => {
          const { title, detail, against } = sentencesOf(seen);
          return (
            <ListRow
              key={seen.type}
              title={title}
              detail={detail}
              end={sure[confidence]}
              below={
                <p className="text-sm">
                  <span className="font-semibold">{words.against}</span> {against}
                </p>
              }
            />
          );
        })}
      </List>
    </section>
  );
}
