import { expect, test } from "vitest";

import { fill, replaceLines } from "./en";

test("a replaced line takes the place of the original, and nothing else changes", () => {
  const lines = { login: { title: "Log in", email: "Email" }, toasts: "What just happened" };
  replaceLines(lines, { "login.title": "Welcome", toasts: "News" });
  expect(lines).toEqual({ login: { title: "Welcome", email: "Email" }, toasts: "News" });
});

test("a name that leads nowhere is left out", () => {
  const lines = { login: { title: "Log in" } };
  replaceLines(lines, { login: "x", "login.gone": "x", "login.title.more": "x", "": "x" });
  expect(lines).toEqual({ login: { title: "Log in" } });
});

test("only the given words are filled in", () => {
  expect(fill("{label} and {label}, {other} {toString}", { label: "A" })).toBe(
    "A and A, {other} {toString}",
  );
});
