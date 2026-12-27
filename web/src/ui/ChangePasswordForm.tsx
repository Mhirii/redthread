import { useMutation, useQueryClient } from "@tanstack/react-query";

import { api } from "../api";
import { ApiFailure } from "../api/client";
import { passwordChange } from "../api/forms";
import { sessionsQuery } from "../api/queries";
import { text } from "../text/en";
import { boxLook } from "./box";
import { Button } from "./Button";
import { ErrorNotice, whatWentWrong } from "./Notice";
import { Password } from "./Password";
import { toast } from "./toast";

/** The field an error is about, by its name. */
function wrongField(error: Error | null) {
  if (!(error instanceof ApiFailure)) return null;
  if (error.code === "wrong_password") return "current";
  return error.code === "weak_password" ? "new" : null;
}

export function ChangePasswordForm() {
  const queries = useQueryClient();
  const change = useMutation({
    mutationFn: api.changePassword,
    // It also ends the other sessions.
    onSuccess: () => queries.invalidateQueries(sessionsQuery),
  });
  const words = text.password;
  const wrong = wrongField(change.error);
  const errorOf = (field: string) =>
    change.error && wrong === field ? whatWentWrong(change.error) : null;
  return (
    <form
      aria-labelledby="change-password"
      className={`flex flex-col gap-5 ${boxLook}`}
      onSubmit={(event) => {
        event.preventDefault();
        if (change.isPending) return;
        const form = event.currentTarget;
        change.mutate(passwordChange(new FormData(form)), {
          onSuccess: () => {
            form.reset();
            toast({ message: words.done });
          },
          onError: (error) => {
            const field = form.elements.namedItem(wrongField(error) ?? "");
            if (field instanceof HTMLInputElement) field.focus();
          },
        });
      }}
    >
      <h2 id="change-password" className="title text-xl">
        {words.title}
      </h2>
      <div className="flex max-w-80 flex-col gap-5">
        <Password
          label={words.current}
          error={errorOf("current")}
          name="current"
          autoComplete="current-password"
          required
        />
        <Password
          label={words.new}
          hint={words.hint}
          error={errorOf("new")}
          name="new"
          autoComplete="new-password"
          required
        />
      </div>
      <ErrorNotice error={wrong ? null : change.error} />
      <div>
        <Button type="submit" working={change.isPending}>
          {words.submit}
        </Button>
      </div>
    </form>
  );
}
