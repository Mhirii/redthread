import { useEffect } from "react";

import { hideLoading, showLoading } from "./drawLoading";

/** Shown at once, and for as long as it is on the page. `now` says what is being waited for. */
export function LoadingScreen({ now }: { now: string }) {
  useEffect(() => {
    showLoading(now, 0);
  }, [now]);
  useEffect(() => hideLoading, []);
  return null;
}
