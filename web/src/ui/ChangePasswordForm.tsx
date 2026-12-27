import { useMutation, useQueryClient } from "@tanstack/react-query";

import { api } from "../api";
import { passwordChange } from "../api/forms";
import { sessionsQuery } from "../api/queries";
import { text } from "../text/en";
import { Button } from "./Button";
import { Field } from "./Field";
import { DoneMessage, ErrorMessage } from "./Message";

export function ChangePasswordForm() {
  const queries = useQueryClient();
  const change = useMutation({
    mutationFn: api.changePassword,
    // It also ends the other sessions.
    onSuccess: () => queries.invalidateQueries(sessionsQuery),
  });
  const words = text.password;
  return (
    <form
      aria-labelledby="change-password"
      className="flex max-w-sm flex-col gap-4 rounded-lg border border-divider bg-panel p-6"
      onSubmit={(event) => {
        event.preventDefault();
        const form = event.currentTarget;
        change.mutate(passwordChange(new FormData(form)), {
          onSuccess: () => {
            form.reset();
          },
        });
      }}
    >
      <h2 id="change-password" className="text-lg font-semibold">
        {words.title}
      </h2>
      <Field
        label={words.current}
        name="current"
        type="password"
        autoComplete="current-password"
        required
      />
      <Field
        label={words.new}
        hint={words.hint}
        name="new"
        type="password"
        autoComplete="new-password"
        required
      />
      <ErrorMessage error={change.error} />
      <Button kind="primary" type="submit" disabled={change.isPending}>
        {words.submit}
      </Button>
      <DoneMessage done={change.isSuccess}>{words.done}</DoneMessage>
    </form>
  );
}
