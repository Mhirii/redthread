// A plain button would be skipped by Safari's Tab key.
import { Button } from "@base-ui/react/button";
import { Toast } from "@base-ui/react/toast";
import { useEffect } from "react";

import { text } from "../text/en";
import { TOAST_STAYS } from "../theme/times";
import { type Action, drawToasts } from "./toast";

type Data = { actions: Action[] };

const manager = Toast.createToastManager<Data>();

function Toasts() {
  const { toasts } = Toast.useToastManager<Data>();
  return toasts.map((item) => (
    <Toast.Root
      key={item.id}
      toast={item}
      className="rounded-m bg-surface-inverse px-4 py-2 font-medium text-on-inverse shadow-float transition-opacity duration-(--speed-base) data-ending-style:opacity-0 data-limited:hidden data-starting-style:opacity-0"
    >
      <Toast.Content className="flex items-center gap-3">
        <Toast.Title render={<p />} />
        {item.data?.actions.map(({ label, run }) => (
          <Button
            key={label}
            className="cursor-pointer font-semibold whitespace-nowrap underline underline-offset-3"
            onClick={() => {
              manager.close(item.id);
              run();
            }}
          >
            {label}
          </Button>
        ))}
      </Toast.Content>
    </Toast.Root>
  ));
}

export default function Toaster() {
  useEffect(
    () =>
      drawToasts(({ message, actions = [] }) => {
        manager.add({
          title: message,
          timeout: TOAST_STAYS[actions.length] ?? TOAST_STAYS[0],
          data: { actions },
        });
      }),
    [],
  );
  return (
    <Toast.Provider toastManager={manager}>
      <Toast.Portal>
        <Toast.Viewport
          aria-label={text.toasts}
          className="fixed bottom-6 left-1/2 z-(--layer-toast) flex w-max max-w-full -translate-x-1/2 flex-col items-center gap-2 px-4"
        >
          <Toasts />
        </Toast.Viewport>
      </Toast.Portal>
    </Toast.Provider>
  );
}
