import { useEffect, useRef } from "react";

/** The page's heading. It takes the focus when the page opens, or a keyboard and a screen reader
 *  would be left where the last page was. The browser tab gets its name too. */
export function PageTitle({
  tab,
  size,
  children,
}: {
  tab: string;
  size: string;
  children: string;
}) {
  const heading = useRef<HTMLHeadingElement>(null);
  useEffect(() => {
    document.title = tab;
    heading.current?.focus();
  }, [tab]);
  return (
    <h1 ref={heading} tabIndex={-1} className={`font-semibold outline-none ${size}`}>
      {children}
    </h1>
  );
}
