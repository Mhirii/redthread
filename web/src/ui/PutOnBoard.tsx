import { useMutation } from "@tanstack/react-query";
import { type ReactNode, useId, useRef } from "react";

import { newId } from "../board/ids";
import { fill, text } from "../text/en";
import { counted } from "../text/when";
import { Button } from "./Button";
import { ErrorNotice } from "./Notice";
import { toast } from "./toast";

const words = text.results.put;

type Props = {
  /** Missing without results to analyze. */
  analysis: "missing" | "running" | "failed" | "done";
  /** A person said what the limits are. Until then nothing is searched for. */
  limits: boolean;
  /** The first file that someone has to decide about. */
  undecided: string | null;
  /** Two scripts could be the main one. */
  script: boolean;
  /** Says how many cards are new. Sent again after a lost answer, the same batch adds nothing twice. */
  put: (batch: string) => Promise<{ cards: number }>;
  /** Opens the board. */
  onDone: () => void;
  /** What else can be done with the run. */
  children?: ReactNode;
  /** Beside other things, and not a bar at the end of the page. */
  inline?: boolean;
};

/** What is in the way, or null. What a person can do comes before what only takes time. */
function whatWaits({
  analysis,
  limits,
  undecided,
  script,
}: Omit<Props, "put" | "onDone" | "inline" | "children">): string | null {
  if (undecided !== null) return fill(words.decide, { name: undecided });
  if (script) return words.script;
  if (analysis === "missing") return words.missing;
  if (analysis === "failed") return words.failed;
  if (!limits) return words.sla;
  return analysis === "running" ? words.running : null;
}

/** The bar at the end of a run's page. It adds a card for each incident, and opens the board. */
export function PutOnBoard({ put, onDone, inline = false, children, ...state }: Props) {
  const line = useId();
  const batch = useRef<string | null>(null);
  const send = useMutation({
    mutationFn: async () => {
      batch.current ??= newId();
      return put(batch.current);
    },
    onSuccess: ({ cards }) => {
      batch.current = null;
      toast({ message: cards === 0 ? words.nothing : counted(words.added, cards) });
      onDone();
    },
  });
  const waits = whatWaits(state);
  // Only at the end of the page, it is a landmark.
  const Place = inline ? "section" : "footer";
  return (
    <Place
      aria-label={words.label}
      className={
        inline
          ? "flex min-w-0 flex-1 basis-80 flex-col items-end gap-2 pb-2"
          : "sticky bottom-0 z-(--layer-tools) flex flex-col gap-3 border-t border-border-card bg-surface-bar px-8 py-3 text-on-bar"
      }
    >
      <ErrorNotice error={send.error} />
      <div
        className={`flex items-center justify-between gap-3 ${inline ? "max-sm:flex-wrap max-sm:justify-end" : "flex-wrap"}`}
      >
        <p
          id={line}
          aria-live="polite"
          className={`min-w-0 flex-1 wrap-anywhere ${inline ? "text-right text-sm text-on-board-muted max-sm:basis-full" : "text-on-bar-muted"}`}
        >
          {waits ?? words.ready}
        </p>
        {children}
        <Button
          look="main"
          size={inline ? "m" : "l"}
          disabled={waits !== null}
          working={send.isPending}
          aria-describedby={line}
          onClick={() => {
            send.mutate();
          }}
        >
          {words.button}
        </Button>
      </div>
    </Place>
  );
}
