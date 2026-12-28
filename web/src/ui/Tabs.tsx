import { Tabs as BaseTabs } from "@base-ui/react/tabs";
import type { ReactNode } from "react";

export type Tab<T extends string> = { value: T; name: string; count?: number; content: ReactNode };

type Props<T extends string> = {
  label: string;
  tabs: readonly Tab<T>[];
  chosen: T;
  onChoose: (value: T) => void;
};

/** Views of the same thing. The row stays, and what is below it scrolls. */
export function Tabs<T extends string>({ label, tabs, chosen, onChoose }: Props<T>) {
  return (
    <BaseTabs.Root
      value={chosen}
      onValueChange={(value: T) => {
        onChoose(value);
      }}
      className="flex min-h-0 flex-1 flex-col"
    >
      <BaseTabs.List
        activateOnFocus
        aria-label={label}
        className="flex flex-none gap-4 border-b border-border-soft px-5"
      >
        {tabs.map(({ value, name, count }) => (
          <BaseTabs.Tab
            key={value}
            value={value}
            className="-mb-px cursor-pointer border-b-2 border-transparent py-2 font-medium text-ink-muted transition-colors duration-(--speed-fast) hover:text-ink data-active:border-ink data-active:text-ink"
          >
            {name}
            {count ? ` ${count}` : null}
          </BaseTabs.Tab>
        ))}
      </BaseTabs.List>
      {tabs.map(({ value, content }) => (
        <BaseTabs.Panel
          key={value}
          value={value}
          className="relative min-h-0 flex-1 overflow-y-auto overscroll-contain px-5 pt-4 pb-20 focus-visible:-outline-offset-2"
        >
          {content}
        </BaseTabs.Panel>
      ))}
    </BaseTabs.Root>
  );
}
