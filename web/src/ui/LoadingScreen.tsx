import { useEffect } from "react";

import { hideLoading, showLoading } from "./drawLoading";

/** Shown for as long as it is on the page, at once or after `wait`. `now` says what is being waited
 *  for. */
export function LoadingScreen({ now, wait = 0 }: { now: string; wait?: number }) {
  useEffect(() => {
    showLoading(now, wait);
  }, [now, wait]);
  useEffect(() => hideLoading, []);
  return null;
}
