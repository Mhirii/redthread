import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import type { ReactNode } from "react";
import { renderToStaticMarkup } from "react-dom/server";
import { expect, test } from "vitest";

import { ApiFailure } from "../api/client";
import { loginRequest, passwordChange } from "../api/forms";
import { sessionsQuery } from "../api/queries";
import type { Session } from "../generated/Session";
import { LoginPage } from "./LoginPage";
import { ErrorMessage } from "./Message";
import { SessionsPage } from "./SessionsPage";

const session = (id: string, more: Partial<Session>): Session => ({
  id,
  label: `Browser ${id}`,
  kind: "browser",
  state: "active",
  current: false,
  created_at: "2026-03-01T10:00:00Z",
  last_used_at: "2026-03-02T10:00:00Z",
  ...more,
});

function render(page: ReactNode, sessions: Session[] = []) {
  const queries = new QueryClient();
  queries.setQueryData(sessionsQuery.queryKey, sessions);
  return renderToStaticMarkup(<QueryClientProvider client={queries}>{page}</QueryClientProvider>);
}

/** The names of the inputs, which the forms read their values by. */
function inputs(markup: string) {
  return [...markup.matchAll(/<input[^>]* name="(\w+)"/g)].map((found) => found[1]);
}

const form = (values: Record<string, string>) => {
  const data = new FormData();
  for (const [name, value] of Object.entries(values)) data.set(name, value);
  return data;
};

test("the login page asks for an email and a password", () => {
  const markup = render(<LoginPage onLoggedIn={() => {}} />);
  expect(inputs(markup)).toEqual(["email", "password"]);
  expect(markup.match(/<label for=/g)).toHaveLength(2);
  expect(loginRequest(form({ email: "a@b.c", password: "p" }))).toEqual({
    email: "a@b.c",
    password: "p",
  });
});

const message = (error: Error) => renderToStaticMarkup(<ErrorMessage error={error} />);

test("each login error has its own message", () => {
  expect(message(new ApiFailure("wrong_credentials"))).toContain("Wrong email or password.");
  expect(message(new ApiFailure("too_many_attempts"))).toContain("Too many failed attempts.");
  expect(message(new ApiFailure("internal"))).toContain("Something went wrong on the server.");
  expect(message(new Error("anything else"))).toContain("Something went wrong on the server.");
});

test("the sessions page marks the current and ended sessions", () => {
  const markup = render(<SessionsPage onLoggedOut={() => {}} />, [
    session("here", { current: true }),
    session("there", {}),
    session("old", { state: "expired" }),
    session("gone", { state: "revoked" }),
  ]);
  // The first one holds the headings.
  const rows = [...markup.matchAll(/<tr.*?<\/tr>/g)].slice(1).map((found) => found[0]);
  expect(rows).toHaveLength(4);
  const [here, there, old, gone] = rows;
  expect(here).toContain("This session");
  expect(here).not.toContain(">Revoke<");
  expect(there).toContain(">Revoke<");
  expect(there).toContain("Browser there");
  // Its type.
  expect(there).toContain(">Browser<");
  expect(there).toContain("Mar 1, 2026");
  expect(there).toContain("Mar 2, 2026");
  expect(old).toContain(">Expired<");
  expect(gone).toContain(">Revoked<");
  expect(`${old}${gone}`).not.toContain("<button");
});

test("the sessions page offers to log out and to change the password", () => {
  const markup = render(<SessionsPage onLoggedOut={() => {}} />);
  expect(markup).toContain(">Log out<");
  expect(markup).toContain(">Log out everywhere else<");
  expect(inputs(markup)).toEqual(["current", "new"]);
  expect(markup).toContain("At least 12 characters.");
  expect(passwordChange(form({ current: "old", new: "new" }))).toEqual({
    current: "old",
    new: "new",
  });
});
