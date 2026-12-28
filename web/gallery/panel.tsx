/* The parts of the opened card, each on its own. */
import { useState } from "react";

import type { Drawing as Shown, Reading } from "../src/api/evidence";
import { checkoutStart } from "../src/api/fake/checkout";
import { inMemory } from "../src/api/fake/memory";
import { DEMO_PARTS } from "../src/api/fake";
import { type Backend, BoardBackend } from "../src/board/backend";
import { Card } from "../src/board/Card";
import { detailOf, type FileLook } from "../src/board/detail";
import { Drawing } from "../src/board/Drawing";
import { EvidenceFile } from "../src/board/EvidenceFile";
import { Fan } from "../src/board/Fan";
import { lookAt } from "../src/board/look";
import { cardElementId } from "../src/board/nodes";
import { Guessed } from "../src/board/PanelEvidence";
import { Bars } from "../src/ui/Bars";
import { Button } from "../src/ui/Button";
import { InPlace } from "../src/ui/InPlace";
import { Message } from "../src/ui/Message";
import { Select } from "../src/ui/Select";
import { PanelPart, SidePanel } from "../src/ui/SidePanel";
import { Source } from "../src/ui/Source";
import { Table } from "../src/ui/Table";
import { Tabs } from "../src/ui/Tabs";
import { toast } from "../src/ui/toast";
import picture from "./picture.svg?url&no-inline";

const LEVELS = [
  { value: "private", name: "Private", hint: "Only you", disabled: true },
  { value: "internal", name: "Internal", hint: "Your team" },
  { value: "public", name: "Client", hint: "Your team and the client" },
] as const;

export function PanelParts() {
  const [level, setLevel] = useState<(typeof LEVELS)[number]["value"]>("internal");
  const [tab, setTab] = useState<"numbers" | "talk">("numbers");
  const [title, setTitle] = useState("Connection pool exhausted");
  return (
    <div className="flex h-150 justify-end overflow-hidden rounded-l border border-border-control">
      <SidePanel
        title={title}
        top="Hypothesis"
        end={<Select label="Who can see it" options={LEVELS} chosen={level} onChoose={setLevel} />}
        head={
          <div className="title py-2 text-2xl">
            <InPlace label="Title" value={title} onSave={setTitle} />
          </div>
        }
        close="Close the panel"
        onClose={() => {
          toast({ message: "Closed" });
        }}
      >
        <Tabs
          label="About this card"
          chosen={tab}
          onChoose={setTab}
          tabs={[
            {
              value: "numbers",
              name: "Numbers",
              content: (
                <>
                  <PanelPart title="Every run">
                    <Bars
                      label="Every run"
                      overWords="outside the limit"
                      bars={[
                        { id: "1", name: "Average", value: "1.2 s", share: 0.28, over: false },
                        { id: "2", name: "Stress", value: "4.2 s", share: 1, over: true },
                        {
                          id: "3",
                          name: "Endurance, all of it",
                          value: "0",
                          share: 0,
                          over: false,
                        },
                      ]}
                    />
                  </PanelPart>
                  <PanelPart title="Failed after it">
                    <Table
                      label="Failed after it"
                      columns={["Action", "Failed requests"]}
                      rows={[
                        { id: "1", name: "POST /payment", cells: [{ value: "14", wrong: true }] },
                        { id: "2", name: "GET /receipt", cells: [{ value: "0" }] },
                      ]}
                    />
                  </PanelPart>
                </>
              ),
            },
            {
              value: "talk",
              name: "Discussion",
              count: 2,
              content: (
                <ul>
                  <Message who="Lena" when="Friday 14:02">
                    Is it the database?
                  </Message>
                  <Message
                    robot
                    who="AI"
                    when="Friday 14:03"
                    facts={["Model: demo-model-2", "Fairly sure", 'Because of "Pool in use"']}
                  >
                    It sits at 46%{" "}
                    <Source
                      number="VIII"
                      name="VIII: Database CPU"
                      onOpen={() => {
                        toast({ message: "Opened" });
                      }}
                    />
                  </Message>
                </ul>
              ),
            },
          ]}
        />
      </SidePanel>
    </div>
  );
}

const DRAWINGS: Shown[] = [
  {
    kind: "curve",
    unit: "",
    limit: 50,
    points: Array.from({ length: 20 }, (_, index) => [index * 60_000, Math.min(50, index * 4)]),
  },
  {
    kind: "log",
    lines: [
      { at: "14:31:02", words: "borrowed connection 49", red: false },
      { at: "14:31:04", words: "pool is full, 38 waiting, and a line that is too long", red: true },
      { at: "", words: "a line without a time", red: false },
    ],
  },
  {
    kind: "code",
    lines: [
      { added: false, words: "pool:", red: false },
      { added: true, words: "size: 20", red: true },
    ],
  },
  {
    kind: "trace",
    steps: [
      { name: "POST /checkout", start: 0, length: 4200, red: false },
      { name: "SELECT orders", start: 2300, length: 1800, red: true },
      { name: "render", start: 4140, length: 60, red: false },
    ],
  },
  {
    kind: "values",
    rows: [
      { name: "Average", value: "1.9 s", red: true },
      { name: "Rows read", value: "4,102,664", red: false },
    ],
  },
  {
    kind: "bars",
    unit: "s",
    bars: [
      { name: "Before", value: 0.2, red: false },
      { name: "After", value: 0.4, red: true },
    ],
  },
  {
    kind: "heat",
    columns: ["200 users", "400 users", "600 users"],
    rows: [
      { name: "over 2 s", shares: [0, 0.3, 1] },
      { name: "under 2 s", shares: [1, 0.7, 0] },
    ],
  },
  {
    kind: "plan",
    steps: [
      { depth: 0, name: "Sort", what: "12 rows", red: false },
      { depth: 1, name: "Index scan", what: "customers, 1 row", red: false },
      { depth: 1, name: "Full scan", what: "orders, 4.1 M rows", red: true },
    ],
  },
];

export function Drawings() {
  return (
    <div className="grid grid-cols-2 gap-4">
      {DRAWINGS.map((drawing) => (
        <div
          key={drawing.kind}
          className="rounded-m border border-border-control bg-surface-file p-3"
        >
          <Drawing name={drawing.kind} drawing={drawing} />
        </div>
      ))}
    </div>
  );
}

const READINGS: Record<string, Reading> = {
  missing: { type: "missing" },
  text: { type: "text", text: "They restarted it at noon." },
  picture: { type: "picture", src: picture },
};
const start = checkoutStart();
const fake: Backend = {
  key: ["gallery"],
  parts: DEMO_PARTS,
  api: () =>
    Promise.resolve({
      ...inMemory(start),
      read: (id) => {
        const reading = READINGS[id];
        return reading ? Promise.resolve(reading) : inMemory(start).read(id);
      },
    }),
};

const fileOf = (id: string, side: FileLook["side"]): FileLook => ({
  id,
  title: id === "missing" ? "Points at missing lines" : `A ${id}`,
  body: "",
  side,
  drawn: null,
  strokes: [],
  time: null,
  link: `link-${id}`,
  guessed: id === "log" ? ["body", "side"] : [],
  version: 1,
});

export function Files() {
  return (
    <BoardBackend value={fake}>
      <div className="grid grid-cols-2 gap-4">
        {Object.keys(READINGS).map((id, index) => (
          <div key={id} className="rounded-m border border-border-control bg-surface-file p-3">
            <EvidenceFile file={fileOf(id, index === 1 ? "against" : "for")} number={index + 1} />
            {index === 0 ? (
              <Guessed file={{ ...fileOf(id, "for"), guessed: ["body"] }} edit={EDIT} />
            ) : null}
          </div>
        ))}
      </div>
    </BoardBackend>
  );
}

const EDIT = { onChange: () => {}, onRight: () => {} };

const cards = lookAt(start.campaign).flatMap((problem) => problem.cards);
const fanned = cards.find(({ title }) => title === "Connection pool exhausted");

/** A stack that opens with a button, since there is no board around it. */
export function Fanned() {
  const [open, setOpen] = useState(false);
  const detail = fanned ? detailOf(start.campaign, fanned.id) : null;
  if (!fanned || !detail) return null;
  return (
    <BoardBackend value={fake}>
      <div className="board grid justify-items-start gap-3 pb-14">
        <Button
          onClick={() => {
            setOpen(true);
          }}
        >
          Fan out
        </Button>
        <Card card={fanned} id={cardElementId(fanned.id)} />
      </div>
      {open ? (
        <Fan
          byKey
          detail={detail}
          bounds={() => document.documentElement.getBoundingClientRect()}
          onPick={() => {
            setOpen(false);
          }}
          onClosed={() => {
            setOpen(false);
          }}
        />
      ) : null}
    </BoardBackend>
  );
}
