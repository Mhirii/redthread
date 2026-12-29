/* What just came to the board or moved on it, so that it can be seen. Nothing on a board that just
   opened. */
import { createContext, useEffect, useState } from "react";

import { BOARD_LANDS } from "../theme/times";
import type { Placed } from "./layout";

const NONE: ReadonlySet<string> = new Set();

/** Cards and seals that land now. */
export const Landing = createContext(NONE);

const cardOf = (one: string) => one.replace(/^(?:suggested|dropped) /u, "");

export const sealOf = (card: string) => `seal ${card}`;

type Now = {
  /** All that is there, and where each card stands. */
  there: ReadonlyMap<string, string>;
  lands: ReadonlySet<string>;
  /** Cards that were there already go somewhere else. */
  glides: boolean;
};

/** `dropped` is the card that someone let go of. While something is held, the others only make
 *  room. */
export function useLanding({ cards }: Placed, isHeld: boolean, dropped: string | null) {
  const there = new Map<string, string>();
  for (const { id, box, card } of cards) {
    // Accepting a suggestion puts it on the board.
    if (card.state !== "suggested") there.set(id, `${box.x} ${box.y}`);
    else there.set(`suggested ${id}`, "");
    if (card.kind === "root_cause" && card.state === "confirmed") there.set(sealOf(id), "");
  }
  if (dropped) there.set(`dropped ${dropped}`, "");
  const [now, setNow] = useState<Now>({ there, lands: NONE, glides: false });
  const added = [...there.keys()].filter((one) => !now.there.has(one));
  const moved = [...there].some(([one, at]) => (now.there.get(one) ?? at) !== at);
  if (added.length > 0 || moved || there.size !== now.there.size) {
    // Another board has nothing in common with this one.
    const known = new Set([...now.there.keys()].map(cardOf));
    const isOther = known.size > 0 && ![...there.keys()].some((one) => known.has(cardOf(one)));
    const names = isOther ? [] : added.map(cardOf);
    setNow({
      there,
      lands: names.length > 0 ? new Set([...now.lands, ...names]) : now.lands,
      glides: now.glides || (moved && !isHeld && !dropped),
    });
  }
  const { lands, glides } = now;
  useEffect(() => {
    if (lands.size === 0 && !glides) return undefined;
    const timer = setTimeout(() => {
      setNow((last) => ({ ...last, lands: NONE, glides: false }));
    }, BOARD_LANDS);
    return () => {
      clearTimeout(timer);
    };
  }, [lands, glides]);
  return { lands, glides };
}
