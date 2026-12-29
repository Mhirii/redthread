import { Toggle } from "@base-ui/react/toggle";
import { ToggleGroup } from "@base-ui/react/toggle-group";
import { useMutation, useQueryClient } from "@tanstack/react-query";
import { useStore } from "zustand";

import { api } from "../api";
import { meQuery } from "../api/queries";
import { showTheme, type Theme, themeStore } from "../state/theme";
import { text } from "../text/en";
import { boxLook } from "./box";
import { ErrorNotice } from "./Notice";
import { PickMotion } from "./PickMotion";

const words = text.theme;

/** Those that every page is ready for. */
const FINISHED: readonly Theme[] = ["casebook", "clean", "detective"];

/** A corner of the board, in the colours of its own theme. */
function Picture({ theme }: { theme: Theme }) {
  const isFlat = theme === "clean";
  return (
    <span data-theme={theme} className="board-ground block overflow-hidden rounded-s">
      <svg aria-hidden="true" viewBox="0 0 200 112" className="block w-full">
        <g className="stroke-border-card">
          <rect x="16" y="20" width="68" height="46" rx="3" className="fill-surface-symptom" />
          <rect x="116" y="46" width="68" height="46" rx="3" className="fill-surface-cause" />
        </g>
        <g strokeWidth="4" strokeLinecap="round">
          <path d="M24 32h20" className="stroke-symptom" />
          <path d="M124 58h20" className="stroke-cause" />
          <path d="M24 44h48M24 54h34M124 70h48M124 80h26" className="stroke-ink-muted" />
        </g>
        <path
          d={isFlat ? "M84 43C100 43 100 69 116 69" : "M78 25Q102 84 122 51"}
          fill="none"
          strokeWidth="2.5"
          strokeLinecap="round"
          className="stroke-thread"
        />
        {isFlat ? null : (
          <g className="fill-thread-pin">
            <circle cx="78" cy="25" r="4" />
            <circle cx="122" cy="51" r="4" />
          </g>
        )}
      </svg>
    </span>
  );
}

/** One picture for each theme, where exactly one is on. */
export function PickTheme({
  themes = FINISHED,
  onChoose,
}: {
  themes?: readonly Theme[];
  onChoose: (theme: Theme) => void;
}) {
  const chosen = useStore(themeStore, ({ theme }) => theme);
  return (
    <ToggleGroup
      aria-label={words.title}
      value={[chosen]}
      onValueChange={([value]) => {
        const theme = themes.find((one) => one === value);
        // Pressing the one that is on would turn it off.
        if (theme) onChoose(theme);
      }}
      className="grid grid-cols-3 gap-3"
    >
      {themes.map((theme) => (
        <Toggle
          key={theme}
          value={theme}
          className="flex cursor-pointer flex-col gap-2 rounded-m border border-border-control p-2 text-left font-medium transition-colors duration-(--speed-fast) hover:tint-hover aria-pressed:border-action aria-pressed:bg-action aria-pressed:text-on-action"
        >
          <Picture theme={theme} />
          <span className="px-1">{words.names[theme]}</span>
        </Toggle>
      ))}
    </ToggleGroup>
  );
}

export function ThemeBox() {
  const queries = useQueryClient();
  const choose = useMutation({
    mutationFn: api.chooseTheme,
    // One after the other, so that the last one stays.
    scope: { id: "theme" },
    onMutate: async (theme) => {
      const before = themeStore.getState().theme;
      showTheme(theme);
      // An older answer must not bring the one before back.
      await queries.cancelQueries(meQuery);
      queries.setQueryData(meQuery.queryKey, (me) => me && { ...me, theme });
      return before;
    },
    onError: (_, __, before) => {
      if (!before) return;
      showTheme(before);
      queries.setQueryData(meQuery.queryKey, (me) => me && { ...me, theme: before });
    },
  });
  return (
    <section aria-labelledby="theme" className={`flex flex-col gap-4 ${boxLook}`}>
      <div>
        <h2 id="theme" className="title text-xl">
          {words.title}
        </h2>
        <p className="mt-1 text-ink-muted">{words.intro}</p>
      </div>
      <PickTheme
        onChoose={(theme) => {
          choose.mutate(theme);
        }}
      />
      <ErrorNotice error={choose.error} />
      <PickMotion />
    </section>
  );
}
