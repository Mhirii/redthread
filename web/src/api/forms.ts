import type { ChangePassword } from "../generated/ChangePassword";
import type { DescribeRun } from "../generated/DescribeRun";
import type { ReadSettings } from "../generated/reading/ReadSettings";
import type { LoginRequest } from "../generated/LoginRequest";
import { METRICS_NAME } from "./sendFile";

function field(form: FormData, name: string): string {
  const value = form.get(name);
  return typeof value === "string" ? value : "";
}

export function loginRequest(form: FormData): LoginRequest {
  return { email: field(form, "email"), password: field(form, "password") };
}

export function passwordChange(form: FormData): ChangePassword {
  return { current: field(form, "current"), new: field(form, "new") };
}

export const newName = (form: FormData): string => field(form, "name");

/** An empty name is none, and the run is called by its number. */
export function runDescription(form: FormData, kind: DescribeRun["kind"]): DescribeRun {
  return { name: field(form, "name").trim() || null, kind };
}

export const browserZone = (): string => Intl.DateTimeFormat().resolvedOptions().timeZone;

/** Nothing said about how to read a file, so everything is found out or guessed. */
export const asItComes: ReadSettings = {
  timezone: null,
  date_order: null,
  row_time: "start",
  accept_broken: false,
};

const LOG_NAME = /\.log(\.gz|\.zip)?$/iu;

/** Logs and tools that write metrics often leave the timezone out, and then it is most likely that
 *  of whoever brings them. Counts only when the file has none. */
export const settingsFor = (name: string): ReadSettings =>
  METRICS_NAME.test(name) || LOG_NAME.test(name)
    ? { ...asItComes, timezone: browserZone() }
    : asItComes;
