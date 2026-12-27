import type { ChangePassword } from "../generated/ChangePassword";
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
