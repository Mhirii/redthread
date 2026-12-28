/* The form for a card that a person makes. */
import { useState } from "react";

import type { CampaignBoard } from "../api/board";
import type { NodeKind } from "../generated/board/NodeKind";
import type { Op } from "../generated/board/Op";
import { text } from "../text/en";
import { FormDialog } from "../ui/FormDialog";
import { Pick } from "../ui/Pick";
import { Select } from "../ui/Select";
import { TextField } from "../ui/TextField";
import { newId } from "./ids";
import { type ProblemLook, runName } from "./look";

const words = text.board.adding.card;

/** A root cause starts as a hypothesis. */
const KINDS = [
  "hypothesis",
  "symptom",
  "recommendation",
  "change",
  "open_question",
  "note",
] as const;
type NewKind = (typeof KINDS)[number];

const NEW_PROBLEM = "new";

function kindOf(kind: NewKind, run: string): NodeKind {
  switch (kind) {
    case "symptom":
      return { type: kind, run, time: null, measured: null, consequences: [] };
    case "hypothesis":
      return {
        type: kind,
        runs: [run],
        status: { type: "open" },
        would_settle: "",
        left_out: null,
      };
    case "recommendation":
      return { type: kind, status: "open", effort: "", values: [] };
    case "change":
      return { type: kind, after: run || null, before: null, values: [] };
    case "open_question":
      return { type: kind, impact: 50, answer: null };
    default:
      return { type: kind };
  }
}

type Props = {
  campaign: CampaignBoard;
  problems: readonly ProblemLook[];
  /** The one it goes into, unless someone picks another. */
  problem: string | null;
  /** The run that is looked at. */
  run: string | null;
  onAdd: (ops: Op[], id: string) => void;
  onClose: () => void;
};

export function NewCard({ campaign, problems, onAdd, onClose, ...start }: Props) {
  // What was seen, or might explain it, belongs to a run.
  const kinds = KINDS.filter(
    (one) => campaign.runs.length > 0 || (one !== "symptom" && one !== "hypothesis"),
  );
  const [kind, setKind] = useState<NewKind>(kinds[0] ?? "note");
  const [title, setTitle] = useState("");
  const [more, setMore] = useState("");
  const [problem, setProblem] = useState(start.problem ?? NEW_PROBLEM);
  const [run, setRun] = useState(start.run ?? campaign.runs.at(-1)?.id ?? "");
  const [missing, setMissing] = useState(false);
  const isNote = kind === "note";
  const inRun = kind === "symptom" || kind === "hypothesis" || kind === "change";
  const onSubmit = () => {
    const [first, rest] = [title.trim(), more.trim()];
    if (!first) {
      setMissing(true);
      return;
    }
    const id = newId();
    const into = problem === NEW_PROBLEM ? newId() : problem;
    const ops: Op[] =
      problem === NEW_PROBLEM ? [{ type: "add_problem", id: into, name: first, place: null }] : [];
    onAdd(
      [
        ...ops,
        {
          type: "add_node",
          id,
          home: { problem: into, place: null },
          level: isNote ? "private" : "internal",
          content: {
            title: isNote ? "" : first,
            body: isNote ? [first, rest].filter(Boolean).join("\n") : rest,
            kind: kindOf(kind, inRun ? run : ""),
            by_person: [],
          },
        },
      ],
      id,
    );
  };
  return (
    <FormDialog
      title={words.title}
      submit={words.add}
      cancel={words.cancel}
      onSubmit={onSubmit}
      onClose={onClose}
    >
      <div className="grid gap-4">
        <Pick
          label={words.kind}
          chosen={kind}
          onChoose={setKind}
          options={kinds.map((value) => ({ value, name: text.board.kinds[value], icon: value }))}
        />
        <TextField
          label={words.asks[kind]}
          value={title}
          onChange={(event) => {
            setTitle(event.target.value);
            setMissing(false);
          }}
          error={missing ? (isNote ? words.missingNote : words.missing) : null}
          {...(isNote ? { hint: words.private } : {})}
        />
        <TextField
          label={words.more}
          lines={2}
          value={more}
          onChange={(event) => {
            setMore(event.target.value);
          }}
        />
        {inRun && campaign.runs.length > 0 ? (
          <Select
            field
            label={words.run}
            chosen={run}
            onChoose={setRun}
            options={campaign.runs.map((one) => ({ value: one.id, name: runName(one) }))}
          />
        ) : null}
        <Select
          field
          label={words.problem}
          chosen={problem}
          onChoose={setProblem}
          options={[
            ...problems.map(({ id, name }) => ({ value: id, name })),
            { value: NEW_PROBLEM, name: words.newProblem },
          ]}
        />
      </div>
    </FormDialog>
  );
}
