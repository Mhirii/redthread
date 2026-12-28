/* Ties the threads and links to what React knows. */
import { useEffect, useLayoutEffect, useRef, useState } from "react";

import { isLow, useEffects } from "../state/effects";
import type { Hangs } from "./hanging";
import { type Scene, Wires } from "./wires";

export function useWires(scene: Scene) {
  const [wires] = useState(() => new Wires());
  /** Where the canvas goes. */
  const host = useRef<HTMLDivElement>(null);
  const low = useEffects(isLow);
  const calm = useEffects((state) => state.calm);
  useLayoutEffect(() => {
    wires.set(scene);
  }, [wires, scene]);
  useEffect(() => {
    const place = host.current;
    if (low || !place) return undefined;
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
  }, [wires, low, calm]);
  return { wires, host, low };
}
