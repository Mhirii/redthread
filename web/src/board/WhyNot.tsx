/* The line that someone may leave after a no. Nobody has to. */
import { useState } from "react";

import type { Op } from "../generated/board/Op";
import type { ProposalId } from "../generated/board/ProposalId";
import { text } from "../text/en";
import { FormDialog } from "../ui/FormDialog";
import { TextField } from "../ui/TextField";

const words = text.board.review.why;
/** As long as core takes. */
const MOST = 500;

type Props = {
  proposal: ProposalId;
  onSave: (op: Op, message: string) => void;
  onClose: () => void;
  onClosed?: () => boolean;
};

export function WhyNot({ proposal, onSave, onClose, onClosed }: Props) {
  const [why, setWhy] = useState("");
  const [missing, setMissing] = useState(false);
  return (
    <FormDialog
      title={words.title}
      submit={words.save}
      cancel={words.cancel}
      onSubmit={() => {
        const said = why.trim();
        setMissing(!said);
        if (said) onSave({ type: "explain_no", id: proposal, why: said }, words.saved);
      }}
      onClose={onClose}
      {...(onClosed ? { onClosed } : {})}
    >
      <TextField
        label={words.label}
        hint={words.hint}
        maxLength={MOST}
        value={why}
        error={missing ? words.missing : null}
        onChange={(event) => {
          setWhy(event.target.value);
          setMissing(false);
        }}
      />
    </FormDialog>
  );
}
