import { Toast } from "@base-ui/react/toast";

import { TOAST_STAYS } from "../theme/times";

export type Action = { label: string; run: () => void };
type Note = {
  message: string;
  actions?: [Action] | [Action, Action];
  /** More than a few words, so it stays as long as one with an action. */
  long?: boolean;
};

export const manager = Toast.createToastManager<{ actions: Action[] }>();

/** Says what happened, in the past tense. Can be called from anywhere. Gives what closes it. */
export function toast({ message, actions, long = false }: Note) {
  const pressable = actions ?? [];
  const id = manager.add({
    title: message,
    timeout: TOAST_STAYS[pressable.length || Number(long)] ?? TOAST_STAYS[0],
    data: { actions: pressable },
  });
  return () => {
    manager.close(id);
  };
}
