import { useEffect, useRef } from "react";

/** Names the browser's tab, and gives the heading the focus when the page opens. Otherwise a keyboard
 *  and a screen reader would be left where the last page was. */
export function usePageTitle(tab: string) {
  const heading = useRef<HTMLHeadingElement>(null);
  useEffect(() => {
    document.title = tab;
  }, [tab]);
  useEffect(() => {
    heading.current?.focus();
  }, []);
  return heading;
}
