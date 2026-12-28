import { afterEach, beforeEach, expect, test, vi } from "vitest";

import type { RunFile } from "../generated/RunFile";
import { ApiFailure } from "./client";
import { asItComes } from "./forms";
import { bytesThere, createTurns, sendFile } from "./sendFile";

const file = (missing: number[]): RunFile => ({
  id: "f",
  run: "r",
  name: "a.jtl",
  kind: "jtl",
  size: 25,
  injector: null,
  state: "uploading",
  part_size: 10,
  missing,
  bytes_read: 0,
  settings: asItComes,
  left_out: false,
  main_script: false,
  outcome: null,
});
const data = new Blob(["0123456789abcdefghijklmno"]);

beforeEach(() => {
  vi.useFakeTimers();
});
afterEach(() => {
  vi.useRealTimers();
});

function server(answers: (number: number) => Error | null = () => null) {
  const got = new Map<number, string>();
  let finished = 0;
  let checked = 0;
  return {
    got,
    finished: () => finished,
    checked: () => checked,
    api: {
      checkLogin: async () => {
        checked += 1;
        return Promise.resolve(new Response());
      },
      sendPart: async (_: string, number: number, part: Blob) => {
        const error = answers(number);
        if (error) throw error;
        got.set(number, await part.text());
        return new Response();
      },
      finishUpload: async () => {
        finished += 1;
        return Promise.resolve(new Response());
      },
    },
  };
}

test("only the missing parts are sent, each with its own bytes", async () => {
  const { api, got, finished } = server();
  let sent = 0;
  await sendFile(api, file([2, 3]), data, createTurns(2), (bytes) => {
    sent += bytes;
  });
  expect(Object.fromEntries(got)).toEqual({ 2: "abcdefghij", 3: "klmno" });
  expect([sent, finished()]).toEqual([15, 1]);
  expect(bytesThere(file([2, 3]))).toBe(10);
  expect(bytesThere(file([]))).toBe(25);
});

test("a part is sent again after a lost connection", async () => {
  let failures = 2;
  const { api, got, finished, checked } = server((number) => {
    if (number !== 1 || failures === 0) return null;
    failures -= 1;
    return new ApiFailure("unreachable");
  });
  const done = sendFile(api, file([1, 2, 3]), data, createTurns(3), () => {});
  await vi.runAllTimersAsync();
  await done;
  expect([got.size, finished()]).toEqual([3, 1]);
  // An expired login can look like that too.
  expect(checked()).toBe(2);
});

test("a refusal ends the file at once, and nothing is put together", async () => {
  const { api, got, finished } = server((number) =>
    number === 1 ? new ApiFailure("bad_part") : null,
  );
  await expect(
    sendFile(api, file([1, 2, 3]), data, createTurns(1), () => {}),
  ).rejects.toMatchObject({ code: "bad_part" });
  await vi.runAllTimersAsync();
  expect([got.size, finished()]).toEqual([0, 0]);
});

test("only a few pieces of work go on at once", async () => {
  const turns = createTurns(2);
  let [now, most] = [0, 0];
  const work = async () => {
    now += 1;
    most = Math.max(most, now);
    await Promise.resolve();
    now -= 1;
  };
  await Promise.all(Array.from({ length: 7 }, async () => turns(work)));
  expect([now, most]).toEqual([0, 2]);
});

test("a small file doesn't wait for all of a big one", async () => {
  const order: string[] = [];
  const api = {
    checkLogin: async () => Promise.resolve(new Response()),
    sendPart: async (id: string, number: number) => {
      await Promise.resolve();
      order.push(`${id}${number}`);
      return new Response();
    },
    finishUpload: async () => Promise.resolve(new Response()),
  };
  const turns = createTurns(3);
  const parts = Array.from({ length: 20 }, (_, at) => at + 1);
  const big = sendFile(api, { ...file(parts), id: "big" }, data, turns, () => {});
  await sendFile(api, { ...file([1]), id: "small" }, data, turns, () => {});
  expect(order.indexOf("small1")).toBeLessThan(7);
  await big;
  expect(order).toHaveLength(21);
});
