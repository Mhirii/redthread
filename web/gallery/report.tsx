import { useState } from "react";

import type { Sentence } from "../src/api/report";
import { checkoutStart, storyCards } from "../src/api/fake/checkout";
import { type Editing, ReportParagraph } from "../src/report/ReportParagraph";
import { LineWork } from "../src/ui/LineWork";
import { PickOne } from "../src/ui/PickOne";

const { campaign } = checkoutStart();
const card = (name: string) => storyCards().get(name)?.id ?? "";

const PLAIN: Sentence = {
  id: "plain",
  text: "At 1,500 users, checkout took 4.2 s for one customer in ten. The limit is 2 s.",
  rests_on: [card("a1"), card("a10")],
  measured: false,
  edited: false,
  changed: [],
};

/** A sentence that rests on cards, chosen, without a card, after a change, and after one is gone. */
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
