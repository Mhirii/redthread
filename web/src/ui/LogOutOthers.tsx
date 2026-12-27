import { AlertDialog } from "@base-ui/react/alert-dialog";
import { useState } from "react";

import { text } from "../text/en";
import { Button, buttonClass } from "./Button";

const fade =
  "transition-opacity duration-(--duration-overlay) data-starting-style:opacity-0 data-ending-style:opacity-0";

export function LogOutOthers({ busy, onConfirm }: { busy: boolean; onConfirm: () => void }) {
  const [open, setOpen] = useState(false);
  const words = text.sessions;
  return (
    <AlertDialog.Root open={open} onOpenChange={setOpen}>
      <AlertDialog.Trigger className={buttonClass()} disabled={busy}>
        {words.logOutOthers}
      </AlertDialog.Trigger>
      <AlertDialog.Portal>
        <AlertDialog.Backdrop className={`fixed inset-0 bg-backdrop ${fade}`} />
        <AlertDialog.Popup
          className={`fixed top-1/2 left-1/2 flex w-full max-w-sm -translate-1/2 flex-col gap-3 rounded-lg border border-divider bg-panel p-6 text-content ${fade}`}
        >
          <AlertDialog.Title className="text-lg font-semibold">
            {words.othersTitle}
          </AlertDialog.Title>
          <AlertDialog.Description className="text-sm">
            {words.othersDescription}
          </AlertDialog.Description>
          <div className="flex justify-end gap-2">
            <AlertDialog.Close className={buttonClass()}>{words.cancel}</AlertDialog.Close>
            <Button
              kind="primary"
              onClick={() => {
                setOpen(false);
                onConfirm();
              }}
            >
              {words.othersConfirm}
            </Button>
          </div>
        </AlertDialog.Popup>
      </AlertDialog.Portal>
    </AlertDialog.Root>
  );
}
