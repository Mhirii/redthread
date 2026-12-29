import { create } from "zustand";

import { api } from "../api";
import { ApiFailure, type Failure } from "../api/client";
import { AT_ONCE, bytesThere, createTurns, PICTURE_NAME, sendFile } from "../api/sendFile";
import { settingsFor } from "../api/forms";
import { nameWithKind, unzip } from "../api/zipped";
import type { RunFile } from "../generated/RunFile";

/** A file on its way from this page. */
type Sending = {
  /** In bytes, with what an earlier try sent. */
  sent: number;
  /** Why it stopped. */
  failure: Failure | null;
};

/** What a person has to know about a ZIP with several files. */
export type ZipTrouble = "leftOut" | "locked" | "nothing" | "noResults";

/** One that the server didn't take, or a ZIP that wasn't taken as a whole. */
export type NotTaken = { key: string; run: string; name: string; size: number } & (
  | { failure: Failure }
  | { zip: ZipTrouble; names: string[] }
);

type Uploads = { sending: Record<string, Sending>; notTaken: NotTaken[] };

/** Files that are on their way. They go on while the person looks at other pages. */
export const useUploads = create<Uploads>()(() => ({ sending: {}, notTaken: [] }));

/** What was chosen, by the ID of its file, to try again without choosing it again. */
const chosen = new Map<string, File>();
const turns = createTurns(AT_ONCE);

const failureOf = (error: unknown): Failure =>
  error instanceof ApiFailure ? error.code : "internal";

const isGoingOn = (one: Sending | undefined) => one !== undefined && one.failure === null;

/** Browsers then ask before the page closes. */
const askFirst = (event: BeforeUnloadEvent) => {
  event.preventDefault();
};
useUploads.subscribe(({ sending }) => {
  if (Object.values(sending).some(isGoingOn)) addEventListener("beforeunload", askFirst);
  else removeEventListener("beforeunload", askFirst);
});

function note(id: string, change: (now: Sending) => Sending | null) {
  useUploads.setState(({ sending }) => {
    const { [id]: now = { sent: 0, failure: null }, ...others } = sending;
    const next = change(now);
    return { sending: next ? { ...others, [id]: next } : others };
  });
}

async function send(file: RunFile, data: File, onChange: () => Promise<void>) {
  chosen.set(file.id, data);
  note(file.id, () => ({ sent: bytesThere(file), failure: null }));
  try {
    await sendFile(api, file, data, turns, (bytes) => {
      note(file.id, (now) => ({ ...now, sent: now.sent + bytes }));
    });
    chosen.delete(file.id);
  } catch (error) {
    note(file.id, (now) => ({ ...now, failure: failureOf(error) }));
    return;
  }
  // First what the server says now, or the file would look half sent for a moment.
  await onChange();
  note(file.id, () => null);
}

/** Sends the rest of a file. What the page knew about it can be old, so the server says what is
 *  missing. */
async function goOn(file: RunFile, data: File, onChange: () => Promise<void>) {
  note(file.id, () => ({ sent: bytesThere(file), failure: null }));
  try {
    const { files } = await api.run(file.run);
    const now = files.find(({ id }) => id === file.id);
    if (now?.state === "uploading") {
      await send(now, data, onChange);
      return;
    }
  } catch (error) {
    note(file.id, (now) => ({ ...now, failure: failureOf(error) }));
    return;
  }
  // Someone else finished it.
  await onChange();
  note(file.id, () => null);
}

/** A ZIP with one file says only later what it holds. */
const RESULTS_NAME = /\.(jtl|zip)(\.gz)?$/iu;

/** Puts the files of each ZIP in its place, and says what it held besides. */
async function withoutZips(
  run: string,
  files: readonly File[],
  there: readonly RunFile[],
): Promise<File[]> {
  const opened = await Promise.all(
    files.map(async (file) => ({ file, inside: await unzip(file).catch(() => null) })),
  );
  const all = opened.flatMap(({ file, inside }) => inside?.files ?? [file]);
  const hasResults = [...all, ...there].some(({ name }) => RESULTS_NAME.test(name));
  const notes: NotTaken[] = [];
  for (const { file, inside } of opened) {
    if (!inside) continue;
    const say = (zip: ZipTrouble, names: string[] = []) => {
      const { name, size } = file;
      notes.push({ key: crypto.randomUUID(), run, name, size, zip, names });
    };
    if (inside.isLocked) say("locked");
    else if (inside.files.length === 0) say("nothing");
    else if (!hasResults) say("noResults");
    if (inside.leftOut.length > 0) say("leftOut", inside.leftOut);
  }
  if (notes.length > 0) {
    useUploads.setState(({ notTaken }) => ({ notTaken: [...notTaken, ...notes] }));
  }
  return all;
}

/** Sends files to a run. One that is only half there goes on where it stopped. */
export async function addFiles(
  run: string,
  dropped: readonly File[],
  /** The files the run has. */
  there: readonly RunFile[],
  /** Called whenever the run has something new. Ends once that is on the page. */
  onChange: () => Promise<void>,
) {
  const started = new Set<string>();
  const isSame = (old: NotTaken) =>
    old.run === run && dropped.some(({ name, size }) => name === old.name && size === old.size);
  useUploads.setState(({ notTaken }) => ({ notTaken: notTaken.filter((old) => !isSame(old)) }));
  const files = await withoutZips(run, dropped, there);
  // One that wasn't taken is tried again now.
  const isAgain = (old: NotTaken) =>
    !("zip" in old) &&
    old.run === run &&
    files.some(({ name, size }) => name === old.name && size === old.size);
  useUploads.setState(({ notTaken }) => ({ notTaken: notTaken.filter((old) => !isAgain(old)) }));
  const add = async (data: File) => {
    const called = await nameWithKind(data);
    const half = there.find(
      ({ id, name, size, state }) =>
        state === "uploading" &&
        name === called &&
        size === data.size &&
        !started.has(id) &&
        !isGoingOn(useUploads.getState().sending[id]),
    );
    if (half) {
      started.add(half.id);
      await goOn(half, data, onChange);
      return;
    }
    try {
      // The server would take it for a card, and the run would never show it.
      if (PICTURE_NAME.test(data.name)) throw new ApiFailure("unsupported_file");
      const body = { name: called, size: data.size, injector: null, settings: settingsFor(called) };
      const file = await api.announceFile(run, body);
      // Before the page shows it, or it would look half sent for a moment.
      note(file.id, () => ({ sent: 0, failure: null }));
      await onChange();
      await send(file, data, onChange);
    } catch (error) {
      const failure = failureOf(error);
      const one = { key: crypto.randomUUID(), run, name: data.name, size: data.size, failure };
      useUploads.setState(({ notTaken }) => ({ notTaken: [...notTaken, one] }));
    }
  };
  // The small ones first, so a script doesn't wait for gigabytes of results.
  await Promise.all(files.toSorted((a, b) => a.size - b.size).map(add));
}

/** Sends the rest of a file that stopped on this page. */
export function sendAgain(file: RunFile, onChange: () => Promise<void>) {
  const data = chosen.get(file.id);
  if (data) void goOn(file, data, onChange);
}

export function forget(key: string) {
  useUploads.setState(({ notTaken }) => ({ notTaken: notTaken.filter((one) => one.key !== key) }));
}
