/* The parts of the board, each on its own. */
import { type ReactNode, useState } from "react";

import { Card } from "../src/board/Card";
import type { CardLook } from "../src/board/look";
import { Problem } from "../src/board/Problem";
import { Button } from "../src/ui/Button";
import { Choice } from "../src/ui/Choice";
import { KeyHint } from "../src/ui/KeyHint";
import { Legend } from "../src/ui/Legend";
import { Menu } from "../src/ui/Menu";
import { Search } from "../src/ui/Search";
import { Tag } from "../src/ui/Tag";
import { toast } from "../src/ui/toast";
import { TopBar } from "../src/ui/TopBar";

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
  runsLine: null,
  filesFor: 2,
  filesAgainst: 1,
  author: "ai",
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

export function Cards() {
  return (
    <>
      <div className="board">
        <Shelf>
          {looks.map((card) => (
            <Card key={card.id} card={card} />
          ))}
          <Card card={plain} current />
          <div className="relative">
            <Card card={plain} />
            <Tag tone="news">New</Tag>
          </div>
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
