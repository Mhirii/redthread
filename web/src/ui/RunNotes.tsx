import type { AnalysisResult } from "../generated/analysis/AnalysisResult";
import type { Note } from "../generated/analysis/Note";
import { fill, text } from "../text/en";
import { counted, hour } from "../text/when";
import { Finding } from "./Finding";
import { List, ListRow } from "./List";
import { namesIn } from "./readResult";
import { ShortList } from "./ShortList";

const words = text.results.phases.notes;

function whenOf({ window: { start, end }, users }: Note): string {
  const time = { start: hour(start), end: hour(end) };
  if (users === 0) return fill(words.when, time);
  return fill(words.whenWith, { ...time, users: counted(text.results.phases.count, users) });
}

/** Slowness that is no problem, such as more users taking longer. */
export function RunNotes({ result }: { result: AnalysisResult }) {
  const notes = result.judged?.detected.notes ?? [];
  if (notes.length === 0) return null;
  const nameOf = namesIn(result);
  return (
    <List label={words.label}>
      {notes.map((note) => (
        <Finding
          key={`${note.kind} ${note.window.start}`}
          title={words.kinds[note.kind]}
          why={whenOf(note)}
        >
          <ShortList
            label={words.kinds[note.kind]}
            // One can be slow in more than one way.
            rows={[...new Set(note.signs.map(({ of }) => nameOf(of)))]}
          >
            {(name) => <ListRow key={name} title={name} />}
          </ShortList>
        </Finding>
      ))}
    </List>
  );
}
