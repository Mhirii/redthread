import { useQuery } from "@tanstack/react-query";

import type { CampaignBoard } from "../api/board";
import { analysisQuery } from "../api/queries";
import type { Run } from "../generated/Run";
import { useStrip } from "../state/strip";
import { fill, text } from "../text/en";
import { counted } from "../text/when";
import { Button } from "../ui/Button";
import { Menu } from "../ui/Menu";
import { ErrorNotice } from "../ui/Notice";
import { PhaseChart } from "../ui/PhasesBox";
import { timeOf } from "../ui/readResult";
import { runName } from "../ui/runName";
import { runSays } from "../ui/runSays";
import { clockText } from "./look";
import { barsUnder, timedSymptoms } from "./strip";

const words = text.board.strip;

type Props = {
  campaign: CampaignBoard;
  run: Run;
  /** Its time stands out. */
  opened: string | null;
  onOpen: (card: string, how: { byKey: boolean }) => void;
};

/** The whole test of one run above the board, with its symptoms under it. */
export function RunStrip({ campaign, run, opened, onOpen }: Props) {
  const { isOpen, choose } = useStrip();
  const analysis = useQuery(analysisQuery(run.id));
  const result = analysis.data?.result ?? null;
  const main = result?.main ?? null;
  const time = result ? timeOf(result) : null;
  const hasChart = main !== null && time !== null && time.end > time.start;
  const symptoms = timedSymptoms(campaign, run.id);
  const { spans, more } = time ? barsUnder(symptoms, time) : { spans: [], more: 0 };
  const lit = symptoms.find(({ id }) => id === opened);
  const marked = lit && time && lit.end >= time.start && lit.start <= time.end ? lit : null;
  return (
    <section
      aria-label={fill(words.label, { run: runName(run) })}
      className="z-(--layer-panel) flex flex-none flex-col gap-1 border-b border-border-card bg-surface-panel px-5 py-1.5 text-ink"
    >
      <div className="flex min-h-(--control-s) items-center gap-3">
        <p aria-live="polite" className="min-w-0 flex-1 truncate font-semibold">
          {analysis.data ? runSays(result, analysis.data.state) : null}
        </p>
        {hasChart && isOpen && more > 0 ? (
          <Menu
            rows={symptoms.map(({ id, name, start }) => ({
              id,
              words: `${clockText(start)} ${name}`,
              onPick: () => {
                onOpen(id, { byKey: true });
              },
            }))}
          >
            <Button size="s">{counted(words.more, more)}</Button>
          </Menu>
        ) : null}
        {hasChart ? (
          <Button
            size="s"
            aria-expanded={isOpen}
            onClick={() => {
              choose(!isOpen);
            }}
          >
            {isOpen ? words.close : words.open}
          </Button>
        ) : null}
      </div>
      <ErrorNotice error={analysis.error} />
      {result && main && hasChart && isOpen ? (
        <PhaseChart
          result={result}
          main={main}
          full
          low
          spans={spans}
          marked={marked}
          onSpan={onOpen}
        />
      ) : null}
    </section>
  );
}
