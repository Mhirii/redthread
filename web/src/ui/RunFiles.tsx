import { useQueryClient } from "@tanstack/react-query";

import { runQuery } from "../api/queries";
import type { RunFile } from "../generated/RunFile";
import { addFiles, forget, type NotTaken, useUploads } from "../state/uploads";
import { fill, text } from "../text/en";
import { amount, size } from "../text/size";
import { boxLook } from "./box";
import { Button } from "./Button";
import { ChooseFiles } from "./DropArea";
import { List, ListRow } from "./List";
import { ApiFailure } from "../api/client";
import { whatWentWrong } from "./Notice";
import { RunFileRow } from "./RunFileRow";

const words = text.files;

/** Sends what was dropped or chosen, and shows it as soon as the server knows about it. */
export function useAddFiles(run: string, files: readonly RunFile[]) {
  const queries = useQueryClient();
  return (chosen: File[]) => {
    void addFiles(run, chosen, files, async () => queries.invalidateQueries(runQuery(run)));
  };
}

export function useNotTaken(run: string) {
  return useUploads((state) => state.notTaken).filter((one) => one.run === run);
}

const NAMED = 5;

function whyNotTaken(one: NotTaken): string {
  if (!("zip" in one)) return whatWentWrong(new ApiFailure(one.failure));
  const names = one.names.slice(0, NAMED).join(", ");
  const others = one.names.length - NAMED;
  return others > 0
    ? fill(words.zip.leftOutMore, { names, count: amount(others) })
    : fill(words.zip[one.zip], { names });
}

/** It counts for nothing until a person says what to do with it. */
const needsSomeone = ({ state, left_out }: RunFile) =>
  !left_out && (state === "refused" || state === "failed");

export function RunFiles({ run, files }: { run: string; files: readonly RunFile[] }) {
  const add = useAddFiles(run, files);
  const notTaken = useNotTaken(run);
  // Among many files, nobody would look for it further down.
  const inOrder = files.toSorted((a, b) => Number(needsSomeone(b)) - Number(needsSomeone(a)));
  return (
    <section
      aria-labelledby="files"
      className={`flex flex-col gap-4 ${boxLook} in-data-over:border-focus`}
    >
      <h2 id="files" className="title text-xl">
        {words.title}
      </h2>
      <List label={words.title}>
        {inOrder.map((file) => (
          <RunFileRow key={file.id} file={file} files={files} />
        ))}
        {notTaken.map((one) => (
          <ListRow
            key={one.key}
            title={one.name}
            detail={whyNotTaken(one)}
            end={
              <>
                <span className="text-sm text-ink-muted">{size(one.size)}</span>
                <Button
                  size="s"
                  aria-label={fill(words.aboutFile, { action: words.remove, name: one.name })}
                  onClick={() => {
                    forget(one.key);
                  }}
                >
                  {words.remove}
                </Button>
              </>
            }
          />
        ))}
      </List>
      <div>
        <ChooseFiles onFiles={add}>{words.more}</ChooseFiles>
      </div>
    </section>
  );
}

/** Before the first file of a run. */
export function NoFiles({ run }: { run: string }) {
  const add = useAddFiles(run, []);
  return <DropHere onFiles={add} />;
}

/** The place to drop files, and what each of them is for. */
export function DropHere({ onFiles }: { onFiles: (files: File[]) => void }) {
  return (
    <div className="flex flex-col gap-8">
      <div className="flex min-h-80 flex-col items-center justify-center gap-4 rounded-l border-2 border-dashed border-on-board-muted p-8 text-center on-board in-data-over:border-focus-on-board">
        <h2 className="title text-2xl">{words.drop}</h2>
        <p className="text-on-board-muted">{words.dropHow}</p>
        <ChooseFiles look="main" onFiles={onFiles}>
          {words.choose}
        </ChooseFiles>
      </div>
      <dl className="grid gap-6 on-board sm:grid-cols-2 lg:grid-cols-4">
        {Object.values(words.needs).map(({ name, why }) => (
          <div key={name}>
            <dt className="font-semibold">{name}</dt>
            <dd className="text-on-board-muted">{why}</dd>
          </div>
        ))}
      </dl>
    </div>
  );
}
