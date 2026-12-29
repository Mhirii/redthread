import { useEffect, useLayoutEffect, useState } from "react";

import { isStill, motionStore } from "../state/motion";

/** Whether the parts of the report come one after the other now. Any key or click shows them all. */
export function useAppearing() {
  const [appears, setAppears] = useState(false);
  useLayoutEffect(() => {
    if (!appears) return;
    const parts = document.querySelectorAll<HTMLElement>(".report-page > *");
    for (const [index, part] of parts.entries()) {
      part.style.setProperty("--turn", String(index));
    }
  }, [appears]);
  useEffect(() => {
    if (!appears) return undefined;
    const end = new AbortController();
    const stop = () => {
      setAppears(false);
    };
    const options = { capture: true, signal: end.signal };
    addEventListener("keydown", stop, options);
    addEventListener("pointerdown", stop, options);
    const last = document.querySelector(".report-page > :last-child");
    last?.addEventListener(
      "animationend",
      (event) => {
        if (event.target === last) stop();
      },
      { signal: end.signal },
    );
    return () => {
      end.abort();
    };
  }, [appears]);
  return {
    appears,
    appear: () => {
      setAppears(!isStill(motionStore.getState()));
    },
  };
}
