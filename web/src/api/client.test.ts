import { expect, test, vi } from "vitest";

import { ANSWER_WAITS, PART_WAITS } from "../theme/times";
import { ApiFailure, createClient, read } from "./client";
import { createApi } from "./endpoints";

const done = () => new Response(null, { status: 204 });
const refused = (status: number, error: string) => Response.json({ error }, { status });
const expired = () => refused(401, "not_logged_in");

/** A server whose access token has expired, and whose refresh answers as told. */
function server(refresh: () => Response = done) {
  const calls: string[] = [];
  let loggedIn = false;
  const send = async (path: string, init: RequestInit) => {
    calls.push(`${init.method} ${path}`);
    if (path === "/api/auth/refresh") {
      const answer = refresh();
      loggedIn = answer.ok;
      return answer;
    }
    if (!loggedIn) return expired();
    return path === "/api/sessions" ? Response.json([]) : done();
  };
  const onLoggedOut = vi.fn<() => void>();
  return { calls, onLoggedOut, api: createApi(createClient(send, onLoggedOut)) };
}

const failsWith = (code: string) => expect.objectContaining({ code });

test("an expired token is renewed and the request sent again, logout included", async () => {
  const { api, calls, onLoggedOut } = server();
  await api.logOut();
  expect(calls).toEqual([
    "POST /api/auth/logout",
    "POST /api/auth/refresh",
    "POST /api/auth/logout",
  ]);
  expect(onLoggedOut).not.toHaveBeenCalled();
});

test("simultaneous requests share one refresh", async () => {
  const { api, calls } = server();
  await Promise.all([api.sessions(), api.revokeSession("a"), api.revokeOtherSessions()]);
  expect(calls.filter((call) => call === "POST /api/auth/refresh")).toHaveLength(1);
  expect(calls).toHaveLength(7);
});

/** A promise, and what settles it. */
function gate() {
  const { promise, resolve } = Promise.withResolvers<void>();
  return { held: promise, release: () => resolve() };
}

test("an answer that arrives after the refresh is retried without another one", async () => {
  const { held, release } = gate();
  const calls: string[] = [];
  let loggedIn = false;
  const api = createApi(
    createClient(
      async (path) => {
        calls.push(path);
        if (path === "/api/auth/refresh") {
          loggedIn = true;
          return done();
        }
        const answer = loggedIn ? done() : expired();
        if (path === "/api/sessions/revoke-others") await held;
        return answer;
      },
      () => {},
    ),
  );
  const slow = api.revokeOtherSessions();
  await api.logOut();
  release();
  await slow;
  expect(calls.filter((path) => path === "/api/auth/refresh")).toHaveLength(1);
});

test("a refused refresh leads to the login page, once", async () => {
  const { api, calls, onLoggedOut } = server(expired);
  const results = await Promise.allSettled([api.sessions(), api.logOut()]);
  expect(results).toEqual([
    { status: "rejected", reason: failsWith("not_logged_in") },
    { status: "rejected", reason: failsWith("not_logged_in") },
  ]);
  expect(calls).toHaveLength(3);
  expect(onLoggedOut).toHaveBeenCalledTimes(1);
});

const offline = () => {
  throw new TypeError("offline");
};

test.each([
  ["a server error", () => refused(500, "internal"), "internal"],
  ["a proxy's error page", () => new Response("<html>", { status: 502 }), "internal"],
  ["no network", offline, "unreachable"],
])("a refresh that fails with %s shows the error and stays", async (_, answer, code) => {
  const { api, calls, onLoggedOut } = server(answer);
  const refreshes = () => calls.filter((call) => call === "POST /api/auth/refresh").length;
  const results = await Promise.allSettled([api.sessions(), api.logOut()]);
  expect(results).toEqual([
    { status: "rejected", reason: failsWith(code) },
    { status: "rejected", reason: failsWith(code) },
  ]);
  expect(refreshes()).toBe(1);
  // The next request tries again.
  await expect(api.logOut()).rejects.toEqual(failsWith(code));
  expect(refreshes()).toBe(2);
  expect(onLoggedOut).not.toHaveBeenCalled();
});

test("a request still refused after a refresh isn't retried again", async () => {
  const calls: string[] = [];
  const onLoggedOut = vi.fn<() => void>();
  const api = createApi(
    createClient(async (path) => {
      calls.push(path);
      return path === "/api/auth/refresh" ? done() : expired();
    }, onLoggedOut),
  );
  await expect(api.sessions()).rejects.toEqual(failsWith("not_logged_in"));
  expect(calls).toHaveLength(3);
  expect(onLoggedOut).toHaveBeenCalledTimes(1);
});

test("wrong credentials never lead to a refresh", async () => {
  const calls: string[] = [];
  const api = createApi(
    createClient(
      async (path) => {
        calls.push(path);
        return refused(401, "wrong_credentials");
      },
      () => {},
    ),
  );
  await expect(api.logIn({ email: "a@b.c", password: "x" })).rejects.toEqual(
    failsWith("wrong_credentials"),
  );
  expect(calls).toEqual(["/api/auth/login"]);
});

test("a server that can't be reached or answers oddly still gives a code", async () => {
  const client = createClient(
    () => Promise.reject(new TypeError("offline")),
    () => {},
  );
  await expect(client("GET", "/api/me")).rejects.toEqual(new ApiFailure("unreachable"));
  const proxy = createClient(
    async () => new Response("<html>", { status: 502 }),
    () => {},
  );
  await expect(proxy("GET", "/api/me")).rejects.toEqual(failsWith("internal"));
});

test("each action sends what the server expects", async () => {
  const sent: unknown[] = [];
  const api = createApi(
    createClient(
      async (path, init) => {
        sent.push([init.method, path, init.body]);
        return path === "/api/sessions" && init.method === "GET" ? Response.json([]) : done();
      },
      () => {},
    ),
  );
  await api.logIn({ email: "a@b.c", password: "p" });
  await expect(api.sessions()).resolves.toEqual([]);
  await api.revokeSession("id-1");
  await api.revokeOtherSessions();
  await api.changePassword({ current: "old", new: "new" });
  await api.logOut();
  expect(sent).toEqual([
    ["POST", "/api/auth/login", '{"email":"a@b.c","password":"p"}'],
    ["GET", "/api/sessions", undefined],
    ["POST", "/api/sessions/id-1/revoke", undefined],
    ["POST", "/api/sessions/revoke-others", undefined],
    ["PUT", "/api/me/password", '{"current":"old","new":"new"}'],
    ["POST", "/api/auth/logout", undefined],
  ]);
});

/** A server that takes the request, then says nothing more. */
const silent = (_: string, init: RequestInit) =>
  new Promise<Response>((_resolve, reject) => {
    init.signal?.addEventListener("abort", () => reject(new DOMException("", "AbortError")));
  });

test("a server that never answers counts as one that can't be reached", async () => {
  vi.useFakeTimers();
  try {
    let failure: unknown;
    const waiting = createClient(silent, () => {})("GET", "/api/me").catch((error: unknown) => {
      failure = error;
    });
    await vi.advanceTimersByTimeAsync(ANSWER_WAITS - 1);
    expect(failure).toBeUndefined();
    await vi.advanceTimersByTimeAsync(1);
    await waiting;
    expect(failure).toEqual(new ApiFailure("unreachable"));
  } finally {
    vi.useRealTimers();
  }
});

test("a refresh that never answers doesn't log anyone out", async () => {
  vi.useFakeTimers();
  try {
    const onLoggedOut = vi.fn<() => void>();
    const client = createClient(
      (path, init) =>
        path === "/api/auth/refresh" ? silent(path, init) : Promise.resolve(expired()),
      onLoggedOut,
    );
    const [result] = await Promise.all([
      Promise.allSettled([client("GET", "/api/me")]),
      vi.advanceTimersByTimeAsync(ANSWER_WAITS),
    ]);
    expect(result).toEqual([{ status: "rejected", reason: failsWith("unreachable") }]);
    expect(onLoggedOut).not.toHaveBeenCalled();
  } finally {
    vi.useRealTimers();
  }
});

/** The start of an answer whose rest never comes. */
const halfway = () =>
  new ReadableStream({
    pull: (stream) => stream.error(new DOMException("", "AbortError")),
  });

test("an answer that can't be read gives a code too", async () => {
  await expect(read(new Response(halfway()))).rejects.toEqual(failsWith("unreachable"));
  await expect(read(new Response("<html>"))).rejects.toEqual(failsWith("internal"));

  const odd = createClient(
    async () => new Response("null", { status: 502 }),
    () => {},
  );
  await expect(odd("GET", "/api/me")).rejects.toEqual(failsWith("internal"));

  const refusedHalfway = createClient(
    async () => new Response(halfway(), { status: 500 }),
    () => {},
  );
  await expect(refusedHalfway("GET", "/api/me")).rejects.toEqual(failsWith("unreachable"));
});

test("a part of a file gets more time than other requests", async () => {
  vi.useFakeTimers();
  try {
    let limit: AbortSignal | null | undefined;
    let sent: RequestInit["body"];
    const client = createClient(
      (_, init) => {
        limit = init.signal;
        sent = init.body;
        return Promise.resolve(done());
      },
      () => {},
    );
    const part = new Blob(["a,b"]);
    await client("PUT", "/api/part", part);
    expect(sent).toBe(part);
    await vi.advanceTimersByTimeAsync(PART_WAITS - 1);
    expect(limit?.aborted).toBe(false);
    await vi.advanceTimersByTimeAsync(1);
    expect(limit?.aborted).toBe(true);
  } finally {
    vi.useRealTimers();
  }
});

test("a part's expired login is renewed, even when the answer never ends", async () => {
  const asked: string[] = [];
  const client = createClient(
    async (path) => {
      asked.push(path);
      const isFirst = asked.length === 1;
      return Promise.resolve(
        isFirst ? new Response(new ReadableStream(), { status: 401 }) : new Response(null),
      );
    },
    () => {},
  );
  await client("PUT", "/api/files/f/parts/1", new Blob(["part"]));
  expect(asked).toEqual(["/api/files/f/parts/1", "/api/auth/refresh", "/api/files/f/parts/1"]);
});

test("results stored before people could correct them can still be shown", async () => {
  const old = { elements: [], dependencies: [{ check: "consistent", guess: false }] };
  const api = createApi(
    createClient(
      async () => Promise.resolve(Response.json(old)),
      () => {},
    ),
  );
  const found = await api.script("r");
  expect([found.guesses, found.chosen, found.dependencies[0]?.said]).toEqual([[], [], null]);
});
