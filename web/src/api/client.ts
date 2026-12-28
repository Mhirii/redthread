/* Sends requests to the API. When the access token has expired, it renews it and sends the request
   again. */
import type { ErrorBody } from "../generated/ErrorBody";
import type { ErrorCode } from "../generated/ErrorCode";
import type { InTheWay } from "../generated/InTheWay";
import { ANSWER_WAITS, PART_WAITS } from "../theme/times";

/** What the API answered, or `unreachable` when it didn't, or not in time. */
export type Failure = ErrorCode | "unreachable";

export class ApiFailure extends Error {
  readonly code: Failure;
  /** What stops an undo, if the person can see it. */
  readonly inTheWay: InTheWay | null;

  constructor(code: Failure, inTheWay: InTheWay | null = null) {
    super(code);
    this.code = code;
    this.inTheWay = inTheWay;
  }
}

export type Send = (path: string, init: RequestInit) => Promise<Response>;

export type Client = (
  method: "GET" | "POST" | "PUT" | "DELETE",
  path: string,
  /** A part of a file is sent as it is and gets more time, and anything else is sent as JSON. */
  body?: Blob | object,
  /** How long the server gets, when it isn't the usual time. */
  waits?: number,
) => Promise<Response>;

/** What an answer holds. */
export async function read<T>(answer: Response): Promise<T> {
  try {
    return await answer.json();
  } catch (error) {
    // Either it isn't JSON, or the rest of it never came.
    throw new ApiFailure(error instanceof SyntaxError ? "internal" : "unreachable");
  }
}

async function failureOf(response: Response): Promise<ErrorBody | null> {
  if (response.ok) return null;
  try {
    const body = await read<Partial<ErrorBody> | null>(response);
    return { ...body, error: body?.error ?? "internal" };
  } catch (error) {
    // A proxy in front of the server can answer with something else.
    if (error instanceof ApiFailure && error.code === "internal") return { error: "internal" };
    throw error;
  }
}

/** Ends a request, also when its answer stops halfway. Once everything is there, it does nothing. */
function timeLimit(after: number = ANSWER_WAITS): AbortSignal {
  const limit = new AbortController();
  setTimeout(() => {
    limit.abort();
  }, after);
  return limit.signal;
}

export function createClient(send: Send, onLoggedOut: () => void): Client {
  let refreshing: Promise<boolean> | null = null;
  let refreshes = 0;

  async function call(limit: AbortSignal, method: string, path: string, body?: object) {
    const init: RequestInit = { method, signal: limit };
    if (body instanceof Blob) {
      init.headers = { "Content-Type": "application/octet-stream" };
      init.body = body;
    } else if (body) {
      init.headers = { "Content-Type": "application/json" };
      init.body = JSON.stringify(body);
    }
    try {
      const response = await send(path, init);
      // The server refuses a part before it has read all of it, and then closes the connection.
      // Safari can wait for the rest of that answer for minutes, and the status says enough.
      if (body instanceof Blob && response.status === 401)
        return { response, failure: { error: "not_logged_in" as const } };
      return { response, failure: await failureOf(response) };
    } catch {
      throw new ApiFailure("unreachable");
    }
  }

  /** False when the login is over. Throws when that couldn't be found out. */
  async function renew(): Promise<boolean> {
    try {
      const { response, failure } = await call(timeLimit(), "POST", "/api/auth/refresh");
      if (response.status === 401) {
        onLoggedOut();
        return false;
      }
      if (failure) throw new ApiFailure(failure.error);
      refreshes += 1;
      return true;
    } finally {
      refreshing = null;
    }
  }

  return async (method, path, body, waits) => {
    // One for both tries. A refresh between them has its own, since other requests may share it.
    const limit = timeLimit(waits ?? (body instanceof Blob ? PART_WAITS : ANSWER_WAITS));
    const refreshesBefore = refreshes;
    let answer = await call(limit, method, path, body);
    // Only this code means the token expired. A wrong password at login is a 401 too.
    if (answer.failure?.error === "not_logged_in") {
      // Another request may have renewed the token while this one was on its way.
      // Simultaneous requests share one refresh, since each one replaces the refresh token.
      if (refreshes !== refreshesBefore || (await (refreshing ??= renew()))) {
        answer = await call(limit, method, path, body);
        if (answer.failure?.error === "not_logged_in") onLoggedOut();
      }
    }
    if (answer.failure) {
      throw new ApiFailure(answer.failure.error, answer.failure.in_the_way ?? null);
    }
    return answer.response;
  };
}
