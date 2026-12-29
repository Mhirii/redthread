/* The symptoms of one run on its time. They come from the cards, so a renamed one, or one that a
   person added, is there too. */
import type { CampaignBoard } from "../api/board";
import type { Measured } from "../generated/board/Measured";
import type { RunId } from "../generated/board/RunId";
import type { ChartSpan, Tone } from "../ui/RunChart";
import { titleOf } from "./detail";

/** Under the chart, or the board would have too little room. */
const BARS = 3;

type Timed = { id: string; name: string; start: number; end: number; tone: Tone };

const TONES = { share: "cause", time: "symptom", per_second: "muted" } as const;
const toneOf = (measured: Measured | null): Tone =>
  measured ? TONES[measured.value.type] : "symptom";

/** Those with a time, in its order. */
export function timedSymptoms(campaign: CampaignBoard, run: RunId): Timed[] {
  return Object.values(campaign.board.nodes)
    .flatMap((node) => {
      const kind = node?.content.kind;
      if (!node || kind?.type !== "symptom" || kind.run !== run || !kind.time) return [];
      const { start, end } = kind.time.window;
      return [
        {
          id: node.id,
          name: titleOf(campaign, node.id),
          start,
          end,
          tone: toneOf(kind.measured),
        },
      ];
    })
    .toSorted((a, b) => a.start - b.start || a.end - b.end);
}

/** The first ones that are within the run get a bar. `more` is how many have none. */
export function barsUnder(symptoms: readonly Timed[], run: { start: number; end: number }) {
  const within = symptoms.filter(({ start, end }) => end >= run.start && start <= run.end);
  const spans = within.slice(0, BARS).map(({ id, name, start, end, tone }): ChartSpan => ({
    id,
    number: null,
    name,
    tone,
    from: Math.max(start, run.start) - run.start,
    to: Math.min(end, run.end) - run.start,
  }));
  return { spans, more: symptoms.length - spans.length };
}
