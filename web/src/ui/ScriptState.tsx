import { useMutation, useQueryClient } from "@tanstack/react-query";

import { api } from "../api";
import { runQuery } from "../api/queries";
import type { RunFile } from "../generated/RunFile";
import type { RunScript } from "../generated/RunScript";
import { fill, text } from "../text/en";
import { amount, size } from "../text/size";
import { Button } from "./Button";
import { ErrorNotice, Notice } from "./Notice";

const words = text.script;

/** Whether the script and the results could be put together, and what a person has to decide. */
export function ScriptState({
  run,
  script,
  files,
}: {
  run: string;
  script: RunScript;
  files: readonly RunFile[];
}) {
  const queries = useQueryClient();
  const choose = useMutation({
    mutationFn: async ({ id, settings, left_out }: RunFile) => {
      await api.changeFile(id, { settings, left_out, main_script: true });
      await queries.invalidateQueries(runQuery(run));
    },
  });
  const { refusal } = script;
  if (script.state === "failed") return <Notice tone="look" title={words.failed} />;
  if (script.state !== "refused" || !refusal) return null;
  if (refusal.code === "choose_main") {
    return (
      <div className="flex flex-col gap-4">
        <Notice
          tone="look"
          title={words.chooseMain}
          actions={files
            .filter(({ id }) => refusal.scripts.includes(id))
            .map((file) => (
              <Button
                key={file.id}
                size="s"
                working={choose.isPending}
                onClick={() => {
                  choose.mutate(file);
                }}
              >
                {fill(words.withSize, { name: file.name, size: size(file.size) })}
              </Button>
            ))}
        >
          {words.chooseMainWhy}
        </Notice>
        <ErrorNotice error={choose.error} />
      </div>
    );
  }
  const name = files.find(({ id }) => id === refusal.script)?.name ?? text.files.another;
  const line = "line" in refusal ? amount(refusal.line) : "";
  return (
    <Notice tone="look" title={fill(words.refused[refusal.code], { name, line })}>
      {words.resultsStillCount}
    </Notice>
  );
}
