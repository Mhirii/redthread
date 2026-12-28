import type { ChangePassword } from "../generated/ChangePassword";
import type { DescribeRun } from "../generated/DescribeRun";
import type { LoginRequest } from "../generated/LoginRequest";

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
