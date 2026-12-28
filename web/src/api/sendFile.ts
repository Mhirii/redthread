import type { RunFile } from "../generated/RunFile";
import { RETRY_WAITS } from "../theme/times";
import { ApiFailure } from "./client";
import type { createApi } from "./endpoints";

type Api = Pick<ReturnType<typeof createApi>, "sendPart" | "finishUpload">;

export type Turns = <T>(work: () => Promise<T>) => Promise<T>;

/** Lets a few pieces of work go on at the same time, in the order they came. */
export function createTurns(most: number): Turns {
  let free = most;
  const waiting: (() => void)[] = [];
  return async (work) => {
    if (free > 0) free -= 1;
    else await new Promise<void>((resolve) => waiting.push(resolve));
    try {
      return await work();
    } finally {
      const next = waiting.shift();
      if (next) next();
      else free += 1;
    }
  };
}

/** Whether trying again a little later can help. */
const canPass = (error: unknown) =>
  !(error instanceof ApiFailure) ||
  ["unreachable", "internal", "files_unavailable", "too_slow", "part_busy"].includes(error.code);

async function persist<T>(work: () => Promise<T>, waits: readonly number[]): Promise<T> {
  const [wait, ...others] = waits;
  try {
    return await work();
  } catch (error) {
    if (wait === undefined || !canPass(error)) throw error;
    await new Promise((resolve) => {
      setTimeout(resolve, wait);
    });
    return persist(work, others);
  }
}

/** How much of a file the server has. */
export function bytesThere({ size, part_size, missing }: RunFile): number {
  const lengths = missing.map((number) => Math.min(part_size, size - (number - 1) * part_size));
  return size - lengths.reduce((sum, length) => sum + length, 0);
}

/** Sends the parts that are missing, then has them put together. */
export async function sendFile(
  api: Api,
  { id, part_size, missing }: RunFile,
  data: Blob,
  turns: Turns,
  onSent: (bytes: number) => void,
) {
  let stopped = false;
  const send = async (number: number) => {
    // One that failed ends the file, so the others needn't start.
    if (stopped) return;
    const start = (number - 1) * part_size;
    const part = data.slice(start, start + part_size);
    try {
      await persist(async () => api.sendPart(id, number, part), RETRY_WAITS);
      onSent(part.size);
    } catch (error) {
      stopped = true;
      throw error;
    }
  };
  await Promise.all(missing.map(async (number) => turns(async () => send(number))));
  await persist(async () => api.finishUpload(id), RETRY_WAITS);
}
