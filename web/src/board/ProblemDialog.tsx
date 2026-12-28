/* Renames a problem, or puts its cards into another one. */
import { useState } from "react";

import type { Op } from "../generated/board/Op";
import { fill, text } from "../text/en";
import { FormDialog } from "../ui/FormDialog";
import { Select } from "../ui/Select";
import { TextField } from "../ui/TextField";
import type { ProblemLook } from "./look";

const words = text.board.problem;
const ALONE = "alone";

type Props = {
  problem: ProblemLook;
  problems: readonly ProblemLook[];
  onSave: (op: Op, message: string) => void;
  onClose: () => void;
};

export function ProblemDialog({ problem, problems, onSave, onClose }: Props) {
  const [name, setName] = useState(problem.name);
  const [into, setInto] = useState(ALONE);
  const [missing, setMissing] = useState(false);
  const other = problems.find(({ id }) => id === into);
  const onSubmit = () => {
    const next = name.trim();
    if (other) {
      const message = fill(words.merged, { name: other.name });
      onSave({ type: "merge_problems", from: problem.id, into }, message);
    } else if (!next) setMissing(true);
    else if (next === problem.name) onClose();
    else onSave({ type: "rename_problem", id: problem.id, name: next }, words.renamed);
  };
  return (
    <FormDialog
      title={words.title}
      submit={words.save}
      cancel={words.cancel}
      onSubmit={onSubmit}
      onClose={onClose}
    >
      <div className="grid gap-4">
        <TextField
          label={words.name}
          value={name}
          disabled={Boolean(other)}
          onChange={(event) => {
            setName(event.target.value);
            setMissing(false);
          }}
          error={missing ? words.missing : null}
        />
        <div>
          <Select
            field
            label={words.into}
            chosen={into}
            onChoose={setInto}
            options={[
              { value: ALONE, name: words.alone },
              ...problems.flatMap((one) =>
                one.id === problem.id ? [] : [{ value: one.id, name: one.name }],
              ),
            ]}
          />
          {other ? <p className="mt-1 text-sm text-ink-muted">{words.mergeHint}</p> : null}
        </div>
      </div>
    </FormDialog>
  );
}
