// A plain button would be skipped by Safari's Tab key.
import { Button } from "@base-ui/react/button";
import { Toast } from "@base-ui/react/toast";

import { useEffect } from "react";

import { text } from "../text/en";
import { type Action, manager } from "./toast";

function Toasts() {
  const { toasts } = Toast.useToastManager<{ actions: Action[] }>();
  const count = toasts.length;
  useEffect(() => {
    // Someone may be typing where the toast shows. Every page keeps room for it at its end.
    if (count > 0) document.activeElement?.scrollIntoView({ block: "nearest" });
  }, [count]);
  return toasts.map((item) => (
    <Toast.Root
      key={item.id}
      toast={item}
      className="pointer-events-auto rounded-m bg-surface-inverse px-4 py-2 font-medium text-on-inverse shadow-float transition-opacity duration-(--speed-base) data-ending-style:opacity-0 data-limited:hidden data-starting-style:opacity-0"
    >
      <Toast.Content className="flex items-center gap-3">
        <Toast.Title render={<p />} className="wrap-anywhere" />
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

/** Has to be on every page. A screen reader only reads what is added to a region it knows, so this is
 *  there before the first toast. */
export function Toaster() {
  return (
    <Toast.Provider toastManager={manager}>
      <Toast.Portal>
        <Toast.Viewport
          aria-label={text.toasts}
          className="pointer-events-none fixed toast-spot left-1/2 z-(--layer-toast) flex w-max max-w-full -translate-x-1/2 flex-col items-center gap-2 px-4"
        >
          <Toasts />
        </Toast.Viewport>
      </Toast.Portal>
    </Toast.Provider>
  );
}
