import { useMutation, useQueryClient } from "@tanstack/react-query";

import { api } from "../api";
import { loginRequest } from "../api/forms";
import { text } from "../text/en";
import { Button } from "./Button";
import { Field } from "./Field";
import { ErrorMessage } from "./Message";
import { PageTitle } from "./PageTitle";

export function LoginPage({ onLoggedIn }: { onLoggedIn: () => void }) {
  const queries = useQueryClient();
  const logIn = useMutation({
    mutationFn: api.logIn,
    onSuccess: () => {
      // Nothing from an earlier login may show up in this one.
      queries.clear();
      onLoggedIn();
    },
  });
  return (
    <main className="flex min-h-dvh items-center justify-center p-6">
      <form
        className="flex w-full max-w-sm flex-col gap-4 rounded-lg border border-divider bg-panel p-6"
        onSubmit={(event) => {
          event.preventDefault();
          logIn.mutate(loginRequest(new FormData(event.currentTarget)));
        }}
      >
        <PageTitle tab={text.login.tab} size="text-xl">
          {text.login.title}
        </PageTitle>
        <Field
          label={text.login.email}
          name="email"
          type="email"
          autoComplete="username"
          required
        />
        <Field
          label={text.login.password}
          name="password"
          type="password"
          autoComplete="current-password"
          required
        />
        <ErrorMessage error={logIn.error} />
        <Button kind="primary" type="submit" disabled={logIn.isPending}>
          {text.login.submit}
        </Button>
      </form>
    </main>
  );
}
