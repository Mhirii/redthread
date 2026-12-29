import { useState } from "react";

import type { Sentence } from "../src/api/report";
import { checkoutStart, storyCards } from "../src/api/fake/checkout";
import { type Editing, ReportParagraph } from "../src/report/ReportParagraph";
import type { Unexplained } from "../src/generated/Unexplained";
import { LineWork } from "../src/ui/LineWork";
import { Button } from "../src/ui/Button";
import { PickOne } from "../src/ui/PickOne";
import { BeforeDownload, ReportFileDialog } from "../src/ui/ReportFileDialog";
import { toast } from "../src/ui/toast";
import { hiddenCards } from "../src/report/hiddenCards";
import { ShowManyDialog } from "../src/report/ShowMany";

const { campaign } = checkoutStart();
const card = (name: string) => storyCards().get(name)?.id ?? "";

const PLAIN: Sentence = {
  id: "plain",
  text: "At 1,500 users, checkout took 4.2 s for one customer in ten. The limit is 2 s.",
  rests_on: [card("a1"), card("a10")],
  measured: false,
  edited: false,
  changed: [],
  instead: null,
};

/** A sentence that rests on cards, chosen, without a card, after a change, after one is gone,
 *  one that would say something else now, one that nobody has written. */
export function Paragraphs() {
  const editing: Editing = {
    campaign,
    current: "chosen",
    sources: true,
    onEnter: () => {},
    onLeave: () => {},
    onEdit: () => {},
    onSource: () => {},
  };
  const gone = "00000000-0000-4000-8000-0000000fffff";
  return (
    <>
      <ReportParagraph {...editing} sentence={{ ...PLAIN, id: "lead" }} lead />
      <ReportParagraph {...editing} sentence={PLAIN} />
      <ReportParagraph {...editing} sentence={{ ...PLAIN, id: "chosen" }} />
      <ReportParagraph {...editing} sentence={{ ...PLAIN, id: "bare", rests_on: [] }} />
      <ReportParagraph
        {...editing}
        sentence={{ ...PLAIN, id: "changed", changed: [card("a10")] }}
      />
      <ReportParagraph
        {...editing}
        sentence={{ ...PLAIN, id: "gone", rests_on: [gone], changed: [gone] }}
      />
      <ReportParagraph {...editing} sentence={{ ...PLAIN, id: "moved", instead: "It took 5 s." }} />
      <ReportParagraph
        {...editing}
        sentence={{ ...PLAIN, id: "missing", text: "", rests_on: [] }}
      />
    </>
  );
}

const RUNS = [
  "Baseline",
  "Average 1",
  "Stress",
  "A run with a name that is much longer than others",
];

export function Picking() {
  const [chosen, setChosen] = useState("Stress");
  return (
    <>
      <PickOne
        label="Pick a run"
        options={RUNS.map((name) => ({ value: name, name }))}
        chosen={chosen}
        onChoose={setChosen}
      />
      <LineWork
        spokes={Array.from({ length: 60 }, (_, minute) => (minute < 21 ? 0.3 : 0.9))}
        look="size-50 opacity-45"
      />
    </>
  );
}

const FILE_RUNS: Unexplained["runs"] = [
  { id: "baseline", name: "Baseline", number: 1, matters_to: ["internal", "client"] },
  { id: "second", name: null, number: 2, matters_to: ["internal"] },
];
const FACTS = { causes: 1, limits: 3, waiting: 1, runs: FILE_RUNS };

/** What someone reads before a file goes out, and the dialog around it. */
export function ReportFiles() {
  const [open, setOpen] = useState(false);
  return (
    <>
      <BeforeDownload version="client" facts={FACTS} />
      <BeforeDownload version="client" facts={{ causes: 0, limits: 0, waiting: 0 }} />
      <div>
        <Button
          onClick={() => {
            setOpen(true);
          }}
        >
          Download a report
        </Button>
      </div>
      {open ? (
        <ReportFileDialog
          facts={FACTS}
          error={null}
          onDownload={() => {
            toast({ message: "Downloaded" });
            setOpen(false);
          }}
          onClose={() => {
            setOpen(false);
          }}
        />
      ) : null}
    </>
  );
}

/** The list before anything is shown. */
export function ManyCards() {
  const [open, setOpen] = useState(false);
  const [ticked, setTicked] = useState<ReadonlySet<string>>(new Set());
  const close = () => {
    setOpen(false);
  };
  return (
    <>
      <div>
        <Button
          onClick={() => {
            setOpen(true);
          }}
        >
          Show many cards
        </Button>
      </div>
      {open ? (
        <ShowManyDialog
          cards={hiddenCards(campaign)}
          ticked={ticked}
          onChange={setTicked}
          onCheck={async () => Promise.resolve()}
          onContinue={close}
          onClose={close}
          onClosed={() => false}
        />
      ) : null}
    </>
  );
}
