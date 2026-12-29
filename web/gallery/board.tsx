/* The parts of the board, each on its own. */
import { type ReactNode, useState } from "react";

import { Card, type CardTag } from "../src/board/Card";
import type { CardLook } from "../src/board/look";
import { Problem } from "../src/board/Problem";
import { EmptyBoard, NotLive, StandsStill } from "../src/board/Said";
import { useWires } from "../src/board/useWires";
import { Wires } from "../src/board/wires";
import type { Links } from "../src/board/threads";
import { useEffects } from "../src/state/effects";
import { chooseMotion } from "../src/state/motion";
import { Button } from "../src/ui/Button";
import { Choice } from "../src/ui/Choice";
import { ChooseFiles } from "../src/ui/DropArea";
import { FormDialog } from "../src/ui/FormDialog";
import { KeyHint } from "../src/ui/KeyHint";
import { Legend } from "../src/ui/Legend";
import { Menu } from "../src/ui/Menu";
import { PageBar } from "../src/ui/PageBar";
import { Pick } from "../src/ui/Pick";
import { Search } from "../src/ui/Search";
import { Select } from "../src/ui/Select";
import { TextField } from "../src/ui/TextField";
import { toast } from "../src/ui/toast";
import { Toggle } from "../src/ui/Toggle";
import { TopBar } from "../src/ui/TopBar";
import { Tray } from "../src/ui/Tray";

const RUNS = [
  { value: "all", name: "All runs" },
  { value: "1", name: "Average" },
  { value: "2", name: "Stress" },
  { value: "3", name: "Endurance with every scenario and the new database" },
];

export function Bar() {
  const [run, setRun] = useState("all");
  const [words, setWords] = useState("");
  const [went, setWent] = useState("");
  return (
    <div className="grid grid-cols-1 gap-2">
      <TopBar
        title="A campaign with a name that is far too long for the bar"
        tab="Components"
        mark="Demo"
        end={
          <Search
            label="Find a card"
            value={words}
            onType={setWords}
            onEnter={() => {
              setWent(words);
            }}
          />
        }
      >
        <Choice label="Show run" options={RUNS} chosen={run} onChoose={setRun} />
      </TopBar>
      <output>Went to: {went}</output>
    </div>
  );
}

const LONG = "with a name that is far too long for the bar and has to be cut off";

/** The bar inside a campaign, and outside of one. */
export function Ways() {
  return (
    <div className="grid grid-cols-1 gap-2">
      <PageBar
        project={{ id: "1", name: `A project ${LONG}` }}
        campaign={{ id: "2", name: `A campaign ${LONG}` }}
        name={`A run ${LONG}`}
        here="runs"
        canReport
        end={<Button look="main">New run</Button>}
      />
      <PageBar project={{ id: "1", name: "Webshop" }} here={null} />
    </div>
  );
}

/** What a board says about itself. */
export function Said() {
  return (
    <div className="flex flex-col gap-4">
      <div className="relative h-40">
        <NotLive />
        <EmptyBoard canAdd />
      </div>
      <div className="relative h-24">
        <EmptyBoard canAdd={false} />
      </div>
      <div className="relative h-24">
        <StandsStill onAnswer={chooseMotion} />
      </div>
    </div>
  );
}

/** The forms and lists for what someone adds. */
export function Adding() {
  const [kind, setKind] = useState("hypothesis");
  const [tray, setTray] = useState(false);
  const [form, setForm] = useState(false);
  const [side, setSide] = useState("one");
  const [saved, setSaved] = useState("");
  return (
    <div className="flex flex-wrap items-start gap-6">
      <div className="w-75">
        <Pick
          label="What is it?"
          chosen={kind}
          onChoose={setKind}
          options={[
            { value: "hypothesis", name: "Hypothesis", icon: "hypothesis" },
            { value: "note", name: "Note", icon: "note" },
          ]}
        />
      </div>
      <div className="w-75">
        <Pick
          label="It speaks"
          chosen={null}
          onChoose={() => {}}
          options={[
            { value: "for", name: "for it", icon: "check" },
            { value: "against", name: "against it", icon: "close" },
          ]}
        />
      </div>
      <div className="w-75">
        <Select
          field
          label="Part of"
          chosen={side}
          onChoose={setSide}
          options={[
            { value: "one", name: "A problem with a name that has no room in its field" },
            { value: "two", name: "Another problem", hint: "With a line about it" },
          ]}
        />
      </div>
      <ChooseFiles
        onFiles={(files) => {
          setSaved(files.map(({ name }) => name).join(", "));
        }}
      >
        Choose files
      </ChooseFiles>
      <Tray
        title="2 loose files"
        hint="Drag one onto a card."
        close="Close the list"
        open={tray}
        onOpen={setTray}
        within={() => document.querySelector("main")}
        content={<p className="mt-2">heap-08h.png</p>}
      >
        <Button>Open the tray</Button>
      </Tray>
      <Button
        onClick={() => {
          setForm(true);
        }}
      >
        Open the form
      </Button>
      <output>Saved: {saved}</output>
      {form ? (
        <FormDialog
          title="Add heap-08h.png"
          hint="Nothing has to be filled in."
          submit="Add it"
          submitKey="Enter"
          cancel="Cancel"
          onSubmit={() => {
            setSaved("heap-08h.png");
            setForm(false);
          }}
          onClose={() => {
            setForm(false);
          }}
        >
          <TextField label="Time" guess="from the file name" defaultValue="05:52" />
        </FormDialog>
      ) : null}
    </div>
  );
}

export function SmallParts() {
  return (
    <div className="flex flex-wrap items-center gap-6">
      <Menu
        rows={[
          { words: "It supports this", icon: "check", onPick: () => toast({ message: "Linked" }) },
          { words: "It speaks against this", icon: "close", onPick: () => {} },
          { words: "It caused this", onPick: () => {}, disabled: true },
        ]}
      >
        <Button>Connect</Button>
      </Menu>
      <span className="flex gap-1.5">
        <KeyHint>Page Down</KeyHint>
        <KeyHint>?</KeyHint>
      </span>
      <Legend
        label="What the colours mean"
        entries={[
          { colour: "symptom", name: "Symptom" },
          { colour: "hypothesis", name: "Hypothesis" },
          { colour: "root_cause", name: "Root cause" },
          { colour: "recommendation", name: "Recommendation" },
          { colour: "change", name: "Change" },
        ]}
        rest="Dashed: waiting for you"
      />
    </div>
  );
}

const plain: CardLook = {
  id: "plain",
  kind: "hypothesis",
  title: "Connection pool exhausted",
  body: "All 50 connections are in use from 14:31.",
  when: null,
  isPrivate: false,
  state: "open",
  status: "Open",
  value: null,
  without: null,
  about: null,
  error: null,
  runsLine: null,
  checkAgain: false,
  filesFor: 2,
  filesAgainst: 1,
  author: "ai",
  foundBy: null,
  stack: null,
  forYou: false,
  runs: null,
  sentence: "Hypothesis: Connection pool exhausted. Open.",
  place: null,
};

const cards: Partial<CardLook>[] = [
  {
    kind: "symptom",
    title: "Checkout p90",
    body: "1 in 12 requests failed after it.",
    when: { run: "Endurance with every scenario and the new database", time: "14:31" },
    status: null,
    value: { amount: "4.2 s", line: "2.2 s over the SLA", within: false },
    runsLine: { values: [1.2, 1.3, 4.2, 2.8], limit: 2 },
    stack: { name: "Failed after it", count: "3 actions", size: 3 },
  },
  {
    kind: "symptom",
    title: "Search p90",
    body: "Still inside the SLA.",
    when: { run: "Stress", time: "no time" },
    status: null,
    value: { amount: "1.9 s", line: "100 ms left", within: true },
  },
  {},
  { state: "confirmed", status: "Confirmed", author: "person" },
  { state: "confirmed", status: "Check again", author: "person", checkAgain: true },
  {
    title: "Garbage collection pauses",
    state: "ruled_out",
    status: "Struck through",
    stack: { name: "GC log", count: "1 file", size: 1 },
  },
  { title: "Locks on the orders table", state: "suggested", status: "Suggested by AI" },
  {
    kind: "root_cause",
    title: "max_connections_per_route_for_the_payment_provider_is_still_the_default",
    state: "confirmed",
    status: "Confirmed",
    stack: { name: "Query plan", count: "3 files", size: 3 },
  },
  { kind: "root_cause", title: "Missing index", status: "Not confirmed yet" },
  {
    kind: "open_question",
    title: "Which pool size?",
    state: "suggested",
    status: "Needs an answer",
  },
  { kind: "open_question", title: "Which pool size?", state: "settled", status: "Answered" },
  { kind: "recommendation", title: "Add the index", status: "Half an hour" },
  {
    kind: "change",
    title: "Pool raised from 20 to 50",
    when: { run: "Before Stress", time: null },
    status: null,
  },
  { kind: "note", title: "", body: "Ask who dropped the index.", isPrivate: true, status: null },
];

const fill = (card: Partial<CardLook>, index: number): CardLook => ({
  ...plain,
  ...card,
  id: `card-${index}`,
});
const looks = cards.map(fill);

const Shelf = ({ children }: { children: ReactNode }) => (
  <div className="flex flex-wrap items-start gap-x-6 gap-y-14 pb-10">{children}</div>
);

const TAGS: CardTag[] = [
  { text: "Worked?", tone: "good" },
  { text: "Again", tone: "look" },
  { text: "Stronger", tone: "news" },
  { text: "New idea", tone: "plain" },
  { text: "Reading the CPU of the busiest node", tone: "news", reading: true },
];

export function Cards() {
  return (
    <>
      <div className="board">
        <Shelf>
          {looks.map((card) => (
            <Card key={card.id} card={card} />
          ))}
          <Card card={plain} current />
          {TAGS.map((tag) => (
            <Card key={tag.text} card={plain} tag={tag} />
          ))}
        </Shelf>
      </div>
      <div className="board" data-level="mid">
        <Shelf>
          {looks.map((card) => (
            <Card key={card.id} card={card} height={card.kind === "note" ? 66 : 170} />
          ))}
        </Shelf>
      </div>
    </>
  );
}

export function Problems() {
  return (
    <div className="board relative h-60">
      <Problem name="Checkout is slow" line="1 for you. Explained: Missing index" />
    </div>
  );
}

const CHAIN: Links = {
  threads: [
    { id: "last", cause: "cause", effect: "idea", step: 1 },
    { id: "first", cause: "idea", effect: "symptom", step: 0 },
  ],
  quiet: [
    { id: "fix", from: "fix", to: "cause", tone: "good", line: "solid" },
    { id: "guess", from: "other", to: "symptom", tone: "plain", line: "suggested" },
    { id: "wrong", from: "wrong", to: "symptom", tone: "muted", line: "ruled_out" },
  ],
};
const CHAINED = [
  { id: "symptom", kind: "symptom", state: "open", x: 20, y: 120 },
  { id: "idea", kind: "hypothesis", state: "confirmed", x: 376, y: 20 },
  { id: "other", kind: "hypothesis", state: "suggested", x: 376, y: 220 },
  { id: "wrong", kind: "hypothesis", state: "ruled_out", x: 376, y: 364 },
  { id: "cause", kind: "root_cause", state: "confirmed", x: 732, y: 80 },
  { id: "fix", kind: "recommendation", state: "open", x: 732, y: 260 },
] as const;
const CARD_HEIGHT = 124;

/** A thread that is confirmed here, and a card that moves. */
export function Threads() {
  const [confirmed, setConfirmed] = useState(true);
  const [moved, setMoved] = useState(false);
  const [current, setCurrent] = useState<string | null>(null);
  const choose = useEffects((state) => state.choose);
  const around = { x: 0, y: 0, width: 1032, height: 500 };
  const topOf = ({ id, y }: (typeof CHAINED)[number]) => (moved && id === "idea" ? y + 60 : y);
  const [wires] = useState(() => new Wires());
  const { host, low } = useWires(wires, {
    stands: new Map(
      CHAINED.map((card) => {
        const place = { x: card.x, y: topOf(card) };
        return [card.id, { box: place, inProblem: place, height: CARD_HEIGHT, problem: around }];
      }),
    ),
    problemOf: () => "problem",
    threads: confirmed ? CHAIN.threads : [],
    quiet: CHAIN.quiet,
    current,
  });
  const { under, over } = wires;
  return (
    <div className="grid gap-3">
      <div className="flex flex-wrap items-center gap-3 bg-surface-panel p-3 text-ink">
        <Button
          onClick={() => {
            setConfirmed(!confirmed);
          }}
        >
          {confirmed ? "Take back" : "Confirm"}
        </Button>
        <Button
          onClick={() => {
            setMoved(!moved);
          }}
        >
          Move the idea
        </Button>
        <Button
          onClick={() => {
            setCurrent(current === "symptom" ? "cause" : "symptom");
          }}
        >
          Next card
        </Button>
        <Toggle label="Low effects" hint="Plain curves" on={low} onChange={choose} />
        <Toggle label="Always on" hint="It can't be turned off" on disabled onChange={choose} />
      </div>
      <div className="board relative h-125 w-258" data-level="near" data-low={low || undefined}>
        <svg ref={under} aria-hidden="true" className="wires wires-under" />
        {CHAINED.map((card) => (
          <div key={card.id} className="absolute" style={{ left: card.x, top: topOf(card) }}>
            <Card
              card={{ ...plain, id: card.id, kind: card.kind, state: card.state, status: null }}
              height={CARD_HEIGHT}
              current={current === card.id}
            />
          </div>
        ))}
        <svg ref={over} aria-hidden="true" className="wires wires-over" />
        <div ref={host} className="pointer-events-none absolute inset-0" />
      </div>
    </div>
  );
}
