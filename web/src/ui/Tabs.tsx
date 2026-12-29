import { Tabs as BaseTabs } from "@base-ui/react/tabs";
import type { ReactNode } from "react";

export type Tab<T extends string> = { value: T; name: string; count?: number; content: ReactNode };

type Props<T extends string> = {
  label: string;
  tabs: readonly Tab<T>[];
  chosen: T;
  onChoose: (value: T) => void;
  /** On a page of its own: the page scrolls, and what someone typed stays when they look away. */
  page?: boolean;
  /** At the end of the row. */
  end?: ReactNode;
};

/** Views of the same thing. The row stays, and what is below it scrolls. */
export function Tabs<T extends string>({
  label,
  tabs,
  chosen,
  onChoose,
  page = false,
  end,
}: Props<T>) {
  return (
    <BaseTabs.Root
      value={chosen}
      onValueChange={(value: T) => {
        onChoose(value);
      }}
      className={page ? "flex flex-col gap-4" : "flex min-h-0 flex-1 flex-col"}
    >
      <div
        className={`flex flex-none flex-wrap items-end justify-between gap-x-6 border-b border-border-soft ${page ? "on-board" : ""}`}
      >
        <BaseTabs.List
          activateOnFocus
          aria-label={label}
          className={`flex flex-none gap-4 ${page ? "" : "px-5"}`}
        >
          {tabs.map(({ value, name, count }) => (
            <BaseTabs.Tab
              key={value}
              value={value}
              // Also the one that is open: it stays when the page would open another one.
              onClick={() => {
                onChoose(value);
              }}
              className={`-mb-px cursor-pointer border-b-2 border-transparent py-2 font-medium transition-colors duration-(--speed-fast) ${page ? "text-on-board-muted hover:text-on-board data-active:border-on-board data-active:text-on-board" : "text-ink-muted hover:text-ink data-active:border-ink data-active:text-ink"}`}
            >
              {name}
              {count ? ` ${count}` : null}
            </BaseTabs.Tab>
          ))}
        </BaseTabs.List>
        {end}
      </div>
      {tabs.map(({ value, content }) => (
        <BaseTabs.Panel
          key={value}
          value={value}
          keepMounted={page}
          className={
            page
              ? "relative"
              : "relative min-h-0 flex-1 overflow-y-auto overscroll-contain px-5 pt-4 pb-20 focus-visible:-outline-offset-2"
          }
        >
          {content}
        </BaseTabs.Panel>
      ))}
    </BaseTabs.Root>
  );
}
