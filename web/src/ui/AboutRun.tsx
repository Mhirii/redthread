import { useMutation, useQueryClient } from "@tanstack/react-query";
import { useState } from "react";

import { api } from "../api";
import { ApiFailure } from "../api/client";
import { runDescription } from "../api/forms";
import { runQuery, runsQuery } from "../api/queries";
import type { Run } from "../generated/Run";
import { fill, text } from "../text/en";
import { boxLook } from "./box";
import { Button } from "./Button";
import { Choice } from "./Choice";
import { ErrorNotice, whatWentWrong } from "./Notice";
import { TextField } from "./TextField";
import { toast } from "./toast";

const words = text.runs;

const KINDS = ["baseline", "load", "stress", "scalability", "other"] as const;
const NO_KIND = "none";
const OPTIONS = [
  { value: NO_KIND, name: words.noKind },
  ...KINDS.map((kind) => ({ value: kind, name: words.kinds[kind] })),
];

/** The name and the type of a run. Both can wait. */
export function AboutRun({ run }: { run: Run }) {
  const queries = useQueryClient();
  // Null until it is touched. Saving sends both, and mustn't undo what someone else said meanwhile.
  const [typed, setTyped] = useState<string | null>(null);
  const [picked, setPicked] = useState<string | null>(null);
  const chosen = picked ?? run.kind ?? NO_KIND;
  const save = useMutation({
    mutationFn: async (form: FormData) =>
      api.describeRun(run.id, runDescription(form, KINDS.find((kind) => kind === chosen) ?? null)),
    onSuccess: async () => {
      void queries.invalidateQueries(runsQuery(run.campaign));
      await queries.invalidateQueries(runQuery(run.id));
      setTyped(null);
      setPicked(null);
      toast({ message: words.saved });
    },
  });
  const wrong = save.error instanceof ApiFailure && save.error.code === "bad_name";
  return (
    <form
      aria-labelledby="about-run"
      className={`flex flex-col gap-4 ${boxLook}`}
      onSubmit={(event) => {
        event.preventDefault();
        if (!save.isPending) save.mutate(new FormData(event.currentTarget));
      }}
    >
      <h2 id="about-run" className="title text-xl">
        {words.about}
      </h2>
      <div className="max-w-100">
        <TextField
          label={words.name}
          name="name"
          value={typed ?? run.name ?? ""}
          onChange={(event) => {
            setTyped(event.currentTarget.value);
          }}
          placeholder={fill(words.unnamed, { number: String(run.number) })}
          error={save.error && wrong ? whatWentWrong(save.error) : null}
          autoComplete="off"
          maxLength={200}
        />
      </div>
      <div>
        <p aria-hidden="true" className="font-medium">
          {words.kind}
        </p>
        <Choice label={words.kind} options={OPTIONS} chosen={chosen} onChoose={setPicked} />
      </div>
      <ErrorNotice error={wrong ? null : save.error} />
      <div>
        <Button type="submit" working={save.isPending}>
          {words.save}
        </Button>
      </div>
    </form>
  );
}
