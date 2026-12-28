import { CSPProvider } from "@base-ui/react/csp-provider";
import { Select as BaseSelect } from "@base-ui/react/select";

import { Icon } from "./Icon";

export type SelectOption<T extends string> = {
  value: T;
  name: string;
  /** Why someone would pick it, or why they can't. */
  hint?: string;
  disabled?: boolean;
};

type Props<T extends string> = {
  label: string;
  options: readonly SelectOption<T>[];
  chosen: T;
  onChoose: (value: T) => void;
  /** In a form: under its label, and as wide as the other fields. */
  field?: boolean;
};

/** One from a list, for when a row of buttons has no room. */
export function Select<T extends string>(props: Props<T>) {
  const { label, options, chosen, onChoose, field = false } = props;
  return (
    // Its own style element would break the content security policy.
    <CSPProvider disableStyleElements>
      <BaseSelect.Root
        items={options.map(({ value, name }) => ({ value, label: name }))}
        value={chosen}
        onValueChange={(value) => {
          if (value !== null && value !== chosen) onChoose(value);
        }}
        modal={false}
      >
        <div className={field ? "grid grid-cols-1 gap-1" : "contents"}>
          {field ? <BaseSelect.Label className="font-medium">{label}</BaseSelect.Label> : null}
          <BaseSelect.Trigger
            {...(field ? {} : { "aria-label": label })}
            className={`flex cursor-pointer items-center gap-2 rounded-m border border-border-field bg-surface-field px-3 whitespace-nowrap text-ink hover:border-ink-muted ${field ? "min-h-(--control-m) w-full" : "min-h-(--control-s) max-w-75 text-sm"}`}
          >
            <BaseSelect.Value className={field ? "flex-1 truncate text-left" : "truncate"} />
            <BaseSelect.Icon className="text-ink-muted">
              <Icon name="down" size={13} />
            </BaseSelect.Icon>
          </BaseSelect.Trigger>
        </div>
        <BaseSelect.Portal>
          <BaseSelect.Positioner
            alignItemWithTrigger={false}
            align={field ? "start" : "end"}
            sideOffset={6}
            className="z-(--layer-menu)"
          >
            <BaseSelect.Popup
              className={`flex max-h-(--available-height) flex-col rounded-l border border-border-control bg-surface-panel p-2 text-ink shadow-float outline-none transition-opacity duration-(--speed-fast) data-ending-style:opacity-0 data-starting-style:opacity-0 ${field ? "w-(--anchor-width)" : "w-75"}`}
            >
              <BaseSelect.List className="min-h-0 overflow-y-auto">
                {options.map(({ value, name, hint, disabled = false }) => (
                  <BaseSelect.Item
                    key={value}
                    value={value}
                    disabled={disabled}
                    className="flex min-h-(--control-m) cursor-pointer items-start gap-2 rounded-m px-3 py-2 outline-none data-disabled:cursor-not-allowed data-highlighted:tint-hover"
                  >
                    <span className="mt-0.5 w-4 flex-none">
                      <BaseSelect.ItemIndicator>
                        <Icon name="check" />
                      </BaseSelect.ItemIndicator>
                    </span>
                    <span className="min-w-0 wrap-anywhere">
                      <BaseSelect.ItemText className={disabled ? "text-ink-muted" : ""}>
                        {name}
                      </BaseSelect.ItemText>
                      {hint ? <span className="block text-sm text-ink-muted">{hint}</span> : null}
                    </span>
                  </BaseSelect.Item>
                ))}
              </BaseSelect.List>
            </BaseSelect.Popup>
          </BaseSelect.Positioner>
        </BaseSelect.Portal>
      </BaseSelect.Root>
    </CSPProvider>
  );
}
