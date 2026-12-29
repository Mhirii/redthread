import { type ReactNode, useEffect, useRef } from "react";

import { ApiFailure } from "../api/client";
import { newName } from "../api/forms";
import { text } from "../text/en";
import { Button } from "./Button";
import { ErrorNotice, whatWentWrong } from "./Notice";
import { TextField } from "./TextField";

type Props = {
  label: string;
  submit: string;
  /** The name it has. Without it, the form makes something new. */
  now?: string;
  working: boolean;
  error: Error | null;
  onName: (name: string) => void;
  /** For a form that was opened. It then takes the focus. */
  onCancel?: () => void;
  cancel?: string;
  /** More to choose, between the name and the button. */
  children?: ReactNode;
};

export const isAboutTheName = (error: Error | null) =>
  error instanceof ApiFailure && (error.code === "bad_name" || error.code === "name_taken");

/** Asks for the name of a project or a campaign. */
export function NameForm({
  label,
  submit,
  now = "",
  working,
  error,
  onName,
  onCancel,
  cancel = text.names.keep,
  children,
}: Props) {
  const form = useRef<HTMLFormElement>(null);
  const opened = onCancel !== undefined;
  const wrong = isAboutTheName(error);
  useEffect(() => {
    if (!opened && !wrong) return;
    const field = form.current?.elements.namedItem("name");
    if (field instanceof HTMLInputElement) field.select();
  }, [opened, wrong]);
  return (
    <form
      ref={form}
      className="flex flex-col gap-4"
      onSubmit={(event) => {
        event.preventDefault();
        if (!working) onName(newName(new FormData(event.currentTarget)));
      }}
    >
      <div className="max-w-100">
        <TextField
          label={label}
          name="name"
          defaultValue={now}
          error={error && wrong ? whatWentWrong(error) : null}
          autoComplete="off"
          maxLength={200}
          required
        />
      </div>
      {children}
      <ErrorNotice error={wrong ? null : error} />
      <div className="flex gap-2">
        <Button type="submit" working={working}>
          {submit}
        </Button>
        {onCancel ? (
          <Button look="quiet" disabled={working} onClick={onCancel}>
            {cancel}
          </Button>
        ) : null}
      </div>
    </form>
  );
}
