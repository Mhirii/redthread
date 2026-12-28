import type { RunFile } from "../generated/RunFile";
import { RETRY_WAITS } from "../theme/times";
import { ApiFailure } from "./client";
import type { createApi } from "./endpoints";

type Api = Pick<ReturnType<typeof createApi>, "checkLogin" | "sendPart" | "finishUpload">;

/** What the server takes as a picture. */
export const PICTURE_NAME = /\.(png|jpe?g|webp)$/i;
export const METRICS_NAME = /\.csv(\.(gz|zip))?$/iu;

/** Parts sent at once. The server holds a few in memory, for everyone together. */
export const AT_ONCE = 3;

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
    let isAgain = false;
    try {
      await persist(async () => {
        // The server refuses a part before it has read all of it. Some browsers then say that the
        // connection broke, so an expired login only shows with something small.
        if (isAgain) await api.checkLogin();
        isAgain = true;
        await api.sendPart(id, number, part);
      }, RETRY_WAITS);
      onSent(part.size);
    } catch (error) {
      stopped = true;
      throw error;
    }
  };
  // A file only holds a few places in the queue, so one that comes later gets its turn too.
  const left = [...missing];
  const sendOn = async (): Promise<void> => {
    const number = stopped ? undefined : left.shift();
    if (number === undefined) return;
    await turns(async () => send(number));
    await sendOn();
  };
  await Promise.all(Array.from({ length: AT_ONCE }, sendOn));
  await persist(async () => api.finishUpload(id), RETRY_WAITS);
}
