import { useEffect } from "react";

/**
 * Buttons go away once they did their work. The focus then moves to the closest row around them that
 * is still there, or else to the title of the page, so the keyboard doesn't start from the top.
 */
export function useKeptFocus() {
  useEffect(() => {
    let last: Element | null = null;
    let rows: HTMLElement[] = [];
    const remember = ({ target }: FocusEvent) => {
      last = target instanceof Element ? target : null;
      rows = [];
      for (let row = last?.closest("li"); row; row = row.parentElement?.closest("li"))
        rows.push(row);
    };
    // Chrome also tells when a button goes away, and at that moment it is still there.
    const forget = ({ target }: FocusEvent) => {
      queueMicrotask(() => {
        if (last === target && last?.isConnected) last = null;
      });
    };
    const watch = new MutationObserver(() => {
      if (!last || last.isConnected) return;
      last = null;
      if (document.activeElement !== document.body) return;
      const row = rows.find((one) => one.isConnected);
      (row ?? document.querySelector<HTMLElement>("main h1"))?.focus();
    });
    document.addEventListener("focusin", remember);
    document.addEventListener("focusout", forget);
    watch.observe(document.body, { childList: true, subtree: true });
    return () => {
      document.removeEventListener("focusin", remember);
      document.removeEventListener("focusout", forget);
      watch.disconnect();
    };
  }, []);
}
