import type { ChangePassword } from "../generated/ChangePassword";
import type { LoginRequest } from "../generated/LoginRequest";
import type { Session } from "../generated/Session";
import type { Client } from "./client";

export function createApi(client: Client) {
  return {
    logIn: (body: LoginRequest) => client("POST", "/api/auth/login", body),
    logOut: () => client("POST", "/api/auth/logout"),
    sessions: async () => {
      const sessions: Session[] = await (await client("GET", "/api/sessions")).json();
      return sessions;
    },
    revokeSession: (id: string) => client("POST", `/api/sessions/${encodeURIComponent(id)}/revoke`),
    revokeOtherSessions: () => client("POST", "/api/sessions/revoke-others"),
    changePassword: (body: ChangePassword) => client("PUT", "/api/me/password", body),
  };
}
