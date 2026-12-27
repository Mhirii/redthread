/* Toasts can come from anywhere, also before the part that draws them has loaded. */
export type Action = { label: string; run: () => void };
export type Note = { message: string; actions?: [Action] | [Action, Action] };

type Show = (note: Note) => void;

let show: Show | null = null;
let waiting: Note[] = [];

/** Says what happened, in the past tense. */
export function toast(note: Note) {
  if (show) show(note);
  else waiting = [...waiting, note];
}

/** Hands over what waited, and everything after it. */
export function drawToasts(draw: Show) {
  show = draw;
  const missed = waiting;
  waiting = [];
  for (const note of missed) draw(note);
  return () => {
    show = null;
  };
}
