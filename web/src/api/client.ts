/* Sends requests to the API. When the access token has expired, it renews it and sends the request
   again. */
import type { ErrorBody } from "../generated/ErrorBody";
import type { ErrorCode } from "../generated/ErrorCode";

/** What the API answered, or `unreachable` when it didn't. */
export type Failure = ErrorCode | "unreachable";

export class ApiFailure extends Error {
  readonly code: Failure;

  constructor(code: Failure) {
    super(code);
    this.code = code;
  }
}

export type Send = (path: string, init: RequestInit) => Promise<Response>;

export type Client = (
  method: "GET" | "POST" | "PUT",
  path: string,
  body?: object,
) => Promise<Response>;

async function failureOf(response: Response): Promise<ErrorCode | null> {
  if (response.ok) return null;
  try {
    const body: Partial<ErrorBody> = await response.json();
    return body.error ?? "internal";
  } catch {
    // A proxy in front of the server can answer with something else.
    return "internal";
  }
}

export function createClient(send: Send, onLoggedOut: () => void): Client {
  let refreshing: Promise<boolean> | null = null;
  let refreshes = 0;

  async function call(method: string, path: string, body?: object) {
    const init: RequestInit = { method };
    if (body) {
      init.headers = { "Content-Type": "application/json" };
      init.body = JSON.stringify(body);
    }
    try {
      const response = await send(path, init);
      return { response, failure: await failureOf(response) };
    } catch {
      throw new ApiFailure("unreachable");
    }
  }

  async function renew(): Promise<boolean> {
    let renewed = false;
    try {
      renewed = (await call("POST", "/api/auth/refresh")).response.ok;
    } catch {
      renewed = false;
    }
    refreshing = null;
    if (renewed) refreshes += 1;
    else onLoggedOut();
    return renewed;
  }

  return async (method, path, body) => {
    const refreshesBefore = refreshes;
    let answer = await call(method, path, body);
    // Only this code means the token expired. A wrong password at login is a 401 too.
    if (answer.failure === "not_logged_in") {
      // Another request may have renewed the token while this one was on its way.
      // Simultaneous requests share one refresh, since each one replaces the refresh token.
      if (refreshes !== refreshesBefore || (await (refreshing ??= renew()))) {
        answer = await call(method, path, body);
        if (answer.failure === "not_logged_in") onLoggedOut();
      }
    }
    if (answer.failure) throw new ApiFailure(answer.failure);
    return answer.response;
  };
}
