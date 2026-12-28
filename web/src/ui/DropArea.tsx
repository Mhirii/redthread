import { type ReactNode, useRef, useState } from "react";

import { Button } from "./Button";
import type { ButtonLook, ButtonSize } from "./buttonLook";

type Props = {
  onFiles: (files: File[]) => void;
  children: ReactNode;
};

const holdsFiles = (event: React.DragEvent) => event.dataTransfer.types.includes("Files");

/** Where files land. The button in it does the same, because dropping is never the only way. */
export function DropArea({ onFiles, className, children }: Props & { className: string }) {
  const [over, setOver] = useState(false);
  return (
    <div
      data-over={over || undefined}
      className={className}
      onDragOver={(event) => {
        if (!holdsFiles(event)) return;
        event.preventDefault();
        setOver(true);
      }}
      onDragLeave={(event) => {
        const to = event.relatedTarget;
        if (!(to instanceof Node && event.currentTarget.contains(to))) setOver(false);
      }}
      onDrop={(event) => {
        if (!holdsFiles(event)) return;
        event.preventDefault();
        setOver(false);
        onFiles([...event.dataTransfer.files]);
      }}
    >
      {children}
    </div>
  );
}

/** Opens the file picker. */
export function ChooseFiles({
  onFiles,
  children,
  one = false,
  ...look
}: Props & { one?: boolean; look?: ButtonLook; size?: ButtonSize }) {
  const input = useRef<HTMLInputElement>(null);
  return (
    <>
      <input
        ref={input}
        type="file"
        multiple={!one}
        hidden
        // oxlint-disable-next-line jsx-a11y/no-aria-hidden-on-focusable -- nothing can focus a hidden input
        aria-hidden="true"
        onChange={(event) => {
          onFiles([...(event.currentTarget.files ?? [])]);
          // Or choosing the same file again would change nothing.
          event.currentTarget.value = "";
        }}
      />
      <Button {...look} onClick={() => input.current?.click()}>
        {children}
      </Button>
    </>
  );
}
