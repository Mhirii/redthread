/* Every sentence people see. Words in {braces} are filled in by `fill`. */
import type { SessionKind } from "../generated/SessionKind";
import type { SessionState } from "../generated/SessionState";
import type { Failure } from "../api/client";

const errors: Record<Failure, string> = {
  wrong_credentials: "Wrong email or password.",
  too_many_attempts: "Too many failed attempts. Wait 15 minutes, then try again.",
  wrong_password: "The current password is wrong.",
  weak_password: "The new password needs at least 12 characters.",
  not_logged_in: "You are no longer logged in. Log in again.",
  forbidden: "You aren't allowed to do that.",
  not_found: "That no longer exists.",
  bad_request: "Something went wrong. Reload the page and try again.",
  other_site: "The request was refused because it didn't come from Redthread's own address.",
  internal: "Something went wrong on the server. Try again.",
  unreachable: "The server can't be reached. Check your connection and try again.",
};

const kinds: Record<SessionKind, string> = { browser: "Browser" };

const states: Record<SessionState, string> = {
  active: "Active",
  expired: "Expired",
  revoked: "Revoked",
};

export const text = {
  locale: "en",
  errors,
  login: {
    tab: "Log in – Redthread",
    title: "Log in to Redthread",
    email: "Email",
    password: "Password",
    submit: "Log in",
  },
  sessions: {
    tab: "Sessions – Redthread",
    title: "Sessions",
    intro: "Everywhere your account is logged in.",
    loading: "Loading sessions…",
    retry: "Try again",
    label: "Session",
    kind: "Type",
    created: "Created",
    lastUsed: "Last used",
    status: "Status",
    actions: "Actions",
    kinds,
    states,
    current: "This session",
    revoke: "Revoke",
    revokeName: "Revoke {label}, last used {lastUsed}",
    revokeDone: "That session is logged out.",
    logOut: "Log out",
    logOutOthers: "Log out everywhere else",
    othersTitle: "Log out everywhere else?",
    othersDescription: "All your other sessions end. This one stays logged in.",
    othersConfirm: "Log them out",
    othersDone: "Your other sessions are logged out.",
    cancel: "Cancel",
  },
  password: {
    title: "Change password",
    current: "Current password",
    new: "New password",
    hint: "At least 12 characters.",
    submit: "Change password",
    done: "Password changed. Your other sessions are logged out.",
  },
  notFound: {
    title: "There is no page here.",
    back: "Go to your sessions",
  },
  broken: "Something went wrong. Reload the page.",
};

export function fill(line: string, values: Record<string, string>): string {
  return line.replaceAll(/\{(\w+)\}/g, (whole, name: string) => values[name] ?? whole);
}
