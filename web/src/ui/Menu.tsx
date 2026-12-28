import { Menu as BaseMenu } from "@base-ui/react/menu";
import type { ReactElement } from "react";

import { Icon, type IconName } from "./Icon";

export type MenuRow = {
  /** Where two can have the same words. */
  id?: string;
  words: string;
  icon?: IconName;
  onPick: () => void;
  disabled?: boolean;
};

/** A short list of actions that opens from a button. */
export function Menu({ rows, children }: { rows: readonly MenuRow[]; children: ReactElement }) {
  return (
    <BaseMenu.Root>
      <BaseMenu.Trigger render={children} />
      <BaseMenu.Portal>
        <BaseMenu.Positioner sideOffset={6} align="start" className="z-(--layer-menu)">
          <BaseMenu.Popup className="max-h-(--available-height) w-75 overflow-y-auto rounded-l border border-border-control bg-surface-panel p-3 text-ink shadow-float outline-none transition-opacity duration-(--speed-fast) data-ending-style:opacity-0 data-starting-style:opacity-0">
            {rows.map(({ id, words, icon, onPick, disabled = false }) => (
              <BaseMenu.Item
                key={id ?? words}
                disabled={disabled}
                onClick={onPick}
                className="flex min-h-(--control-m) cursor-pointer items-center gap-2 rounded-m px-3 py-2 data-disabled:cursor-not-allowed data-disabled:faded data-highlighted:tint-hover"
              >
                {icon ? <Icon name={icon} /> : null}
                {words}
              </BaseMenu.Item>
            ))}
          </BaseMenu.Popup>
        </BaseMenu.Positioner>
      </BaseMenu.Portal>
    </BaseMenu.Root>
  );
}
