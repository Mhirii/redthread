import { useMutation } from "@tanstack/react-query";
import { type ReactNode, useEffect, useRef, useState } from "react";

import { text } from "../text/en";
import { FormDialog } from "./FormDialog";
import { isAboutTheName } from "./NameForm";
import { ErrorNotice, whatWentWrong } from "./Notice";
import { TextField } from "./TextField";

type Props = {
  title: string;
  label: string;
  submit: string;
  /** The name it has. Without it, the dialog makes something new. */
  now?: string;
  /** The dialog stays until this is done, and says what went wrong. */
  onName: (name: string) => Promise<unknown>;
  onClose: () => void;
  /** More to choose, below the name. */
  children?: ReactNode;
};

/** Asks for the name of a project or a campaign, over the page. */
export function NameDialog({ title, label, submit, now = "", onName, onClose, children }: Props) {
  const [name, setName] = useState(now);
  const field = useRef<HTMLDivElement>(null);
  const save = useMutation({ mutationFn: onName, onSuccess: onClose });
  const isWrong = isAboutTheName(save.error);
  useEffect(() => {
    if (isWrong) field.current?.querySelector("input")?.select();
  }, [isWrong]);
  return (
    <FormDialog
      title={title}
      submit={submit}
      cancel={text.names.cancel}
      onSubmit={() => {
        if (!save.isPending) save.mutate(name);
      }}
      onClose={onClose}
    >
      <div ref={field} className="flex flex-col gap-4">
        <TextField
          label={label}
          name="name"
          value={name}
          onChange={(event) => {
            setName(event.currentTarget.value);
          }}
          // Typing takes the place of the old name.
          onFocus={(event) => {
            event.currentTarget.select();
          }}
          error={save.error && isWrong ? whatWentWrong(save.error) : null}
          autoComplete="off"
          maxLength={200}
          required
        />
        {children}
        <ErrorNotice error={isWrong ? null : save.error} />
      </div>
    </FormDialog>
  );
}
