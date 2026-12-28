import { afterEach, beforeEach, expect, test, vi } from "vitest";

import { ApiFailure } from "../api/client";
import { asItComes } from "../api/forms";
import type { RunFile } from "../generated/RunFile";

const announceFile = vi.fn<() => Promise<RunFile>>();
const sendPart = vi.fn<(file: string, number: number, part: Blob) => Promise<void>>();
const finishUpload = vi.fn<() => Promise<void>>();
const run = vi.fn<() => Promise<{ files: RunFile[] }>>();
vi.mock("../api", () => ({
  api: { announceFile, sendPart, finishUpload, run, checkLogin: finishUpload },
}));
const listen = vi.fn<(name: string) => void>();
const unlisten = vi.fn<(name: string) => void>();
vi.stubGlobal("addEventListener", listen);
vi.stubGlobal("removeEventListener", unlisten);

const { addFiles, sendAgain, useUploads } = await import("./uploads");

const half: RunFile = {
  id: "half",
  run: "r",
  name: "big.jtl",
  kind: "jtl",
  size: 6,
  injector: null,
  state: "uploading",
  part_size: 3,
  missing: [2],
  bytes_read: 0,
  settings: asItComes,
  left_out: false,
  main_script: false,
  outcome: null,
};
const sending = () => useUploads.getState().sending;

beforeEach(() => {
  sendPart.mockResolvedValue();
  finishUpload.mockResolvedValue();
  run.mockResolvedValue({ files: [half] });
});
afterEach(() => {
  vi.clearAllMocks();
});

test("the same file goes on, and another one with its name is new", async () => {
  await addFiles("r", [new File(["abcdef"], "big.jtl")], [half], async () => {});
  expect(sendPart.mock.calls.map(([id, number]) => [id, number])).toEqual([["half", 2]]);
  expect(announceFile).not.toHaveBeenCalled();

  announceFile.mockResolvedValue({ ...half, id: "new", size: 3, missing: [1] });
  await addFiles("r", [new File(["xyz"], "big.jtl")], [half], async () => {});
  expect(announceFile).toHaveBeenCalledOnce();
  expect(sendPart).toHaveBeenLastCalledWith("new", 1, expect.any(Blob));
});

test("going on asks the server what is missing", async () => {
  const data = new File(["abcdef"], "big.jtl");
  // The page still believes that nothing arrived.
  await addFiles("r", [data], [{ ...half, missing: [1, 2] }], async () => {});
  expect(sendPart.mock.calls.map(([, number]) => number)).toEqual([2]);

  sendPart.mockRejectedValueOnce(new ApiFailure("bad_part"));
  await addFiles("r", [data], [half], async () => {});
  expect(sending()).toMatchObject({ half: { failure: "bad_part" } });
  sendPart.mockClear();
  sendAgain({ ...half, missing: [1, 2] }, async () => {});
  await vi.waitFor(() => {
    expect(sending()).toEqual({});
  });
  expect(sendPart.mock.calls.map(([, number]) => number)).toEqual([2]);
});

test("a file counts as sent once the page knows what the server says now", async () => {
  const seen: boolean[] = [];
  await addFiles("r", [new File(["abcdef"], "big.jtl")], [half], async () => {
    await Promise.resolve();
    seen.push("half" in sending());
  });
  expect(seen).toEqual([true]);
  expect(sending()).toEqual({});
});

test("the browser asks before the page closes, but only during an upload", async () => {
  const asked: number[] = [];
  sendPart.mockImplementation(async () => {
    asked.push(listen.mock.calls.length);
    return Promise.resolve();
  });
  await addFiles("r", [new File(["abcdef"], "big.jtl")], [half], async () => {});
  expect(asked[0]).toBeGreaterThan(0);
  expect(listen).toHaveBeenLastCalledWith("beforeunload", expect.any(Function));
  expect(unlisten).toHaveBeenLastCalledWith("beforeunload", expect.any(Function));
  expect(unlisten.mock.invocationCallOrder.at(-1)).toBeGreaterThan(
    listen.mock.invocationCallOrder.at(-1) ?? Infinity,
  );
});

test("a file that wasn't taken is only listed until it is chosen again", async () => {
  const data = new File(["abcdef"], "again.jtl");
  announceFile.mockRejectedValue(new ApiFailure("unreachable"));
  await addFiles("r", [data, new File(["ab"], "other.jtl")], [], async () => {});
  await addFiles("r", [data], [], async () => {});
  const names = useUploads.getState().notTaken.map(({ name }) => name);
  expect(names.toSorted()).toEqual(["again.jtl", "other.jtl"]);
});
