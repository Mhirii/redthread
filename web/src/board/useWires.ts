/* Ties the threads and links to what React knows. */
import { useEffect, useLayoutEffect, useRef } from "react";
import { useStore } from "zustand";

import { isLow, useEffects } from "../state/effects";
import { themeStore } from "../state/theme";
import type { Hangs } from "./hanging";
import type { Scene, Wires } from "./wires";

export function useWires(wires: Wires, scene: Scene) {
  /** Where the canvas goes. */
  const host = useRef<HTMLDivElement>(null);
  const low = useEffects(isLow);
  const calm = useEffects((state) => state.calm);
  const theme = useStore(themeStore, (state) => state.theme);
  const plain = theme === "clean";
  useLayoutEffect(() => {
    wires.pinless(plain);
  }, [wires, plain]);
  useLayoutEffect(() => {
    wires.set(scene);
  }, [wires, scene]);
  useEffect(() => {
    const place = host.current;
    if (low || plain || !place) return undefined;
    const { foundSlow, foundUnable } = useEffects.getState();
    let gone = false;
    let hangs: Hangs | null = null;
    // Only now, so that the cards never wait for it. Until then the threads are plain curves.
    const load = async () => {
      try {
        const { hang } = await import("./hanging");
        if (gone) return;
        hangs = await hang(place, calm, foundSlow);
        if (gone) hangs.destroy();
        else wires.hangOn(hangs);
      } catch {
        if (!gone) foundUnable();
      }
    };
    void load();
    return () => {
      gone = true;
      wires.hangOn(null);
      hangs?.destroy();
    };
    // oxlint-disable-next-line react/exhaustive-effect-dependencies -- the canvas keeps the colours of the theme it was made in
  }, [wires, low, calm, plain, theme]);
  return { host, low };
}
