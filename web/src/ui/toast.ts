import { Toast } from "@base-ui/react/toast";

import { TOAST_STAYS } from "../theme/times";

export type Action = { label: string; run: () => void };
type Note = { message: string; actions?: [Action] | [Action, Action] };

export const manager = Toast.createToastManager<{ actions: Action[] }>();

/** Says what happened, in the past tense. Can be called from anywhere. */
export function toast({ message, actions }: Note) {
  const pressable = actions ?? [];
  manager.add({
    title: message,
    timeout: TOAST_STAYS[pressable.length] ?? TOAST_STAYS[0],
    data: { actions: pressable },
  });
}
