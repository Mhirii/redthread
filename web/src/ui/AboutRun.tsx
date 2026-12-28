import { useMutation, useQueryClient } from "@tanstack/react-query";
import { useState } from "react";

import { api } from "../api";
import { ApiFailure } from "../api/client";
import { runDescription } from "../api/forms";
import { runQuery, runsQuery } from "../api/queries";
import type { Run } from "../generated/Run";
import type { RunFile } from "../generated/RunFile";
import { fill, text } from "../text/en";
import { boxLook } from "./box";
import { Button } from "./Button";
import { Choice } from "./Choice";
import { guessRun } from "./guessRun";
import { ErrorNotice, whatWentWrong } from "./Notice";
import { GuessTag, TextField } from "./TextField";
import { toast } from "./toast";

const words = text.runs;

const KINDS = ["baseline", "load", "stress", "scalability", "other"] as const;
const NO_KIND = "none";
const OPTIONS = [
  { value: NO_KIND, name: words.noKind },
  ...KINDS.map((kind) => ({ value: kind, name: words.kinds[kind] })),
];

/** A file that is left out or was refused says nothing about the run. */
const counts = ({ left_out, outcome }: RunFile) => !left_out && outcome?.kind !== "refused";

/** The name and the type of a run. Both can wait. */
export function AboutRun({ run, files }: { run: Run; files: readonly RunFile[] }) {
  const queries = useQueryClient();
  // Only until someone said something.
  const said = run.name !== null || run.kind !== null;
  const guess = said ? { name: null, kind: null } : guessRun(files.filter(counts));
  // Null until it is touched, since a guess can still come with the next file. Saving sends both,
  // and mustn't undo what someone else said meanwhile.
  const [typed, setTyped] = useState<string | null>(null);
  const [picked, setPicked] = useState<string | null>(null);
  const chosen = picked ?? run.kind ?? guess.kind ?? NO_KIND;
  const isGuess = typed === null && guess.name !== null;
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
          value={typed ?? run.name ?? guess.name ?? ""}
          onChange={(event) => {
            setTyped(event.currentTarget.value);
          }}
          {...(isGuess ? { guess: words.guess } : {})}
          placeholder={fill(words.unnamed, { number: String(run.number) })}
          error={save.error && wrong ? whatWentWrong(save.error) : null}
          autoComplete="off"
          maxLength={200}
        />
      </div>
      <div>
        <p className="font-medium">
          {words.kind}
          {picked === null && guess.kind !== null ? <GuessTag>{words.guess}</GuessTag> : null}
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
