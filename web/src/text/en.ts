/* Every sentence people see. Words in {braces} are filled in by `fill`. */
import type { SessionKind } from "../generated/SessionKind";
import type { SessionState } from "../generated/SessionState";
import type { Failure } from "../api/client";

const errors: Record<Failure, string> = {
  wrong_credentials: "Wrong email or password.",
  too_many_attempts: "Too many failed attempts. Wait 15 minutes, then try again.",
  wrong_password: "The current password is wrong.",
  weak_password: "The new password needs at least 12 characters.",
  bad_name: "A name needs 1 to 200 characters, on one line.",
  name_taken: "That name is already used here.",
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
  toasts: "What just happened",
  loading: {
    app: "Fetching the case files from the archive.",
    page: "Pulling the next page from the drawer.",
    slow: "Slower than it should be. We noticed too.",
    failed: "Redthread didn't finish loading.",
    failedHint: "Check your connection, then try again.",
    retry: "Try again",
  },
  fields: {
    showPassword: "Show password",
  },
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
    detail: "{kind}. Last used {lastUsed}, logged in {created}.",
    kinds,
    states,
    current: "This session",
    revoke: "Revoke",
    revokeName: "Revoke {label}, last used {lastUsed}",
    revokeTitle: "Revoke this session?",
    revokeConsequence: "{label} is logged out within 10 minutes. Unsaved text there is lost.",
    revokeKeep: "Keep it",
    revokeDone: "Session revoked",
    logOut: "Log out",
    logOutOthers: "Log out everywhere else",
    othersTitle: "Log out everywhere else?",
    othersConsequence:
      "All your other sessions end within 10 minutes, and unsaved text there is lost. This one stays logged in.",
    othersKeep: "Keep them",
    othersConfirm: "Log them out",
    othersDone: "Logged out everywhere else",
  },
  password: {
    title: "Change password",
    current: "Current password",
    new: "New password",
    hint: "At least 12 characters.",
    submit: "Change password",
    done: "Password changed, and logged out everywhere else",
  },
  notFound: {
    tab: "No page here – Redthread",
    title: "There is no page here.",
    back: "Go to your sessions",
  },
  broken: {
    tab: "Something went wrong – Redthread",
    title: "Something went wrong",
    what: "This page can't be shown.",
  },
};

export function fill(line: string, values: Record<string, string>): string {
  return line.replaceAll(/\{(\w+)\}/g, (whole, name: string) => values[name] ?? whole);
}
