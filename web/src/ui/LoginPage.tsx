import { useMutation, useQueryClient } from "@tanstack/react-query";

import { api } from "../api";
import { loginRequest } from "../api/forms";
import { text } from "../text/en";
import { boxLook } from "./box";
import { Button } from "./Button";
import { ErrorNotice } from "./Notice";
import { PageTitle } from "./PageTitle";
import { Password } from "./Password";
import { TextField } from "./TextField";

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
        className={`flex w-full max-w-100 flex-col gap-5 ${boxLook}`}
        onSubmit={(event) => {
          event.preventDefault();
          if (!logIn.isPending && !logIn.isSuccess)
            logIn.mutate(loginRequest(new FormData(event.currentTarget)));
        }}
      >
        <PageTitle tab={text.login.tab}>{text.login.title}</PageTitle>
        <TextField
          label={text.login.email}
          name="email"
          type="email"
          autoComplete="username"
          required
        />
        <Password
          label={text.login.password}
          name="password"
          autoComplete="current-password"
          required
        />
        <ErrorNotice error={logIn.error} />
        <Button look="main" size="l" type="submit" working={logIn.isPending || logIn.isSuccess}>
          {text.login.submit}
        </Button>
      </form>
    </main>
  );
}
