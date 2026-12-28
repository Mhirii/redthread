import { useState } from "react";

import { ApiFailure } from "../src/api/client";
import type { BanishedProject } from "../src/generated/BanishedProject";
import type { Obliteration } from "../src/generated/Obliteration";
import { BanishedProjects } from "../src/ui/BanishedProjects";
import { Button } from "../src/ui/Button";
import { DeleteProject } from "../src/ui/DeleteProject";
import { ObliterateDialog } from "../src/ui/ObliterateDialog";

const LONG = "Weihnachtsgeschäftslastspitzentest".repeat(6).slice(0, 200);

const banished: BanishedProject[] = [
  { id: "1", name: "Checkout Q3", workspace: { id: "a", name: "Team Shop" }, days_left: 30 },
  { id: "2", name: "Black Friday", workspace: null, days_left: 1 },
  { id: "3", name: LONG, workspace: { id: "a", name: "Team Shop" }, days_left: 12 },
];

type State = {
  words: string;
  name?: string;
  went?: Obliteration;
  starting?: boolean;
  error?: Error;
};

const STATES: State[] = [
  { words: "Ask for the name" },
  { words: "Ask for a long name", name: LONG },
  { words: "On its way", starting: true },
  { words: "Refused", error: new ApiFailure("bad_request") },
  { words: "Running", went: { state: "running", left: null } },
  {
    words: "Can't be reached",
    went: { state: "running", left: null },
    error: new ApiFailure("unreachable"),
  },
  { words: "Gone", went: { state: "done", left: null } },
  { words: "A long name is gone", name: LONG, went: { state: "done", left: null } },
  { words: "Failed", went: { state: "failed", left: { files: 3, rows: 1_200 } } },
  { words: "Failed, nothing known", went: { state: "failed", left: null } },
];

/** Deleting a project, with the dialog in every state. */
export function Deleting() {
  const [open, setOpen] = useState<{ state: State; by: HTMLElement } | null>(null);
  return (
    <>
      <DeleteProject
        project={{ id: "1", name: LONG }}
        onGoing={() => {}}
        onGone={async () => Promise.resolve()}
      />
      <BanishedProjects projects={banished} />
      <div className="flex flex-wrap gap-3">
        {STATES.map((state) => (
          <Button
            key={state.words}
            onClick={({ currentTarget: by }) => {
              setOpen({ state, by });
            }}
          >
            {state.words}
          </Button>
        ))}
      </div>
      {open ? (
        <ObliterateDialog
          name={open.state.name ?? "Checkout Q3"}
          contents={{ runs: 12, cards: 214, bytes: 8_300_000_000 }}
          went={open.state.went ?? null}
          starting={open.state.starting ?? false}
          error={open.state.error ?? null}
          by={open.by}
          onObliterate={() => {
            setOpen({ ...open, state: { words: "", went: { state: "running", left: null } } });
          }}
          onClose={() => {
            setOpen(null);
          }}
        />
      ) : null}
    </>
  );
}
