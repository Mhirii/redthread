import { useMutation, useQueryClient } from "@tanstack/react-query";
import { useRef, useState } from "react";

import { api } from "../api";
import { analysisQuery } from "../api/queries";
import type { AnalysisResult } from "../generated/analysis/AnalysisResult";
import type { Phase } from "../generated/analysis/Phase";
import type { RunAnalysis } from "../generated/RunAnalysis";
import { text } from "../text/en";
import { areSame, edgesOf, fitsIn, placedIn, type Placed, withEdges } from "./movedEdges";
import type { MovableEdges } from "./PhasesBox";
import { sourceOf } from "./readResult";

const words = text.results.phases;
/** The server only takes edges on whole 10 s, in milliseconds. */
const STEP = 10_000;

/** With the guess that the edges were moved on. */
type Kept = { placed: Placed; guess: Phase[] };

function said({ edges, from }: Placed, result: AnalysisResult): string[] {
  if (from === "moved") return [words.byHand];
  // A run of one phase has no edge.
  const source = [sourceOf(result), ...(edges.length > 0 ? [words.drag] : [])];
  return from === "set_aside" ? [words.setAside, ...source] : source;
}

/** Moves the edges of a real run. Its result comes with the edges where they are now, and with the
 *  figures from before until the server has the new ones. */
export function useMovedEdges(run: string, analysis: RunAnalysis | undefined) {
  const queries = useQueryClient();
  // From the first move until the server has them.
  const [held, setHeld] = useState<Placed | null>(null);
  // An arrow key that is held down moves an edge faster than the server answers. Only the last
  // place waits.
  const next = useRef<Kept | null>(null);
  // The last one that the server still has to answer.
  const sent = useRef<Placed | null>(null);
  // The result on the page when it last answered. What it said only counts for that one.
  const [answeredOn, setAnsweredOn] = useState<AnalysisResult | null>(null);
  const save = useMutation({
    scope: { id: `phases ${run}` },
    mutationFn: async () => {
      const kept = next.current;
      next.current = null;
      if (!kept) return;
      const { placed, guess } = kept;
      const answer =
        placed.from === "moved"
          ? api.movePhases(run, { edges: [...placed.edges], guess })
          : api.resetPhases(run);
      // After a refusal too, because the phases may be others by now.
      await answer.catch(() => null);
      await queries.invalidateQueries(analysisQuery(run));
      setHeld((now) => (now === placed ? null : now));
      if (sent.current === placed) sent.current = null;
      setAnsweredOn(queries.getQueryData(analysisQuery(run).queryKey)?.result ?? null);
      await answer;
    },
  });
  const result = analysis?.result;
  const found = analysis && placedIn(analysis);
  if (!result || !found) return { result: null };

  // The old result says that edges are set aside until the new one is there, also after the way back.
  const isBack = found.from === "set_aside" && analysis.state !== "read";
  const isForgotten = isBack && answeredOn === result && !save.error;
  const placed: Placed = isForgotten ? { ...found, from: "guessed" } : found;
  const now = held && fitsIn(result, held.edges) ? held : placed;
  const start = result.phases[0]?.phase.window.start ?? 0;
  const keep = (to: Placed) => {
    setHeld(to);
    const isWaiting = next.current !== null;
    sent.current = to;
    next.current = { placed: to, guess: result.guess };
    if (!isWaiting) save.mutate();
  };
  const moved = (since: readonly number[]): Placed => ({
    edges: since.map((edge) => start + edge),
    from: "moved",
  });
  const edges: MovableEdges = {
    said: said(now, result),
    canGoBack: now.from !== "guessed",
    step: STEP,
    apart: 1,
    error: answeredOn === result ? save.error : null,
    onMove: (since) => {
      setHeld(moved(since));
    },
    onLetGo: (since) => {
      const to = moved(since);
      // Back where it was, so there is nothing to save.
      if (areSame(to.edges, (sent.current ?? placed).edges)) setHeld(sent.current);
      else keep(to);
    },
    onBack: () => {
      keep({ edges: edgesOf(result.guess), from: "guessed" });
    },
  };
  return { result: withEdges(result, now.edges), edges };
}
