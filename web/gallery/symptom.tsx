/* A symptom as an algorithm finds it, on its card, opened, and with its failures fanned out. */
import "../src/theme/panel.css";

import { useState } from "react";

import type { CampaignBoard } from "../src/api/board";
import { DEMO_PARTS } from "../src/api/fake";
import { checkoutStart } from "../src/api/fake/checkout";
import { inMemory } from "../src/api/fake/memory";
import type { Consequence } from "../src/generated/board/Consequence";
import type { NodeContent } from "../src/generated/board/NodeContent";
import { type Backend, BoardBackend, useWork } from "../src/board/backend";
import { Card } from "../src/board/Card";
import { CardPanel } from "../src/board/CardPanel";
import { detailOf } from "../src/board/detail";
import { Fan } from "../src/board/Fan";
import { lookAt } from "../src/board/look";
import { cardElementId } from "../src/board/nodes";
import { Shown } from "../src/board/Shown";
import { Button } from "../src/ui/Button";
import { Choice } from "../src/ui/Choice";
import { toast } from "../src/ui/toast";

const start = checkoutStart();
const { campaign } = start;
const SHOWN = "Login fails for 40 s";
const node = Object.values(campaign.board.nodes).find((one) => one?.content.title === SHOWN);

const ACTIONS = ["Submit order", "Search", "Pay", "Open the basket"];
/** 200 requests, most of them in one of four user actions. */
const REQUESTS = Array.from({ length: 200 }, (_, index) => ({
  id: `request-${index}`,
  action: index < 160 ? ACTIONS[index % ACTIONS.length] : undefined,
  name: `POST /step/${index + 1}`,
}));
const SHOP = ACTIONS.flatMap((name) => {
  const inside = REQUESTS.filter(({ action }) => action === name).map(({ id, name: request }) => ({
    id,
    names: ["Shoppers", name, request],
    is_transaction: false,
  }));
  return [{ id: name, names: ["Shoppers", name], is_transaction: true }].concat(inside);
});

const fake: Backend = {
  key: ["gallery", "symptom"],
  parts: DEMO_PARTS,
  api: () => Promise.resolve({ ...inMemory(start), elements: () => Promise.resolve(SHOP) }),
};

const LONG = "checkout_with_every_item_of_the_basket_and_the_address_of_the_customer_".repeat(2);
const long = (number: number) => `${number}_${LONG}`.slice(0, 120);
const path = (number: number) => `GET /catalogue/section-${number}/items`;
const FORTY = Array.from({ length: 40 }, (_, index) => index + 1);

const failure = (name: string, failed: number, skipped: number): Consequence => ({
  element: null,
  name,
  failed_samples: failed,
  skipped_samples: skipped,
  via: [],
});

const MINUTE = 60_000;
const SINCE = new Date(2026, 8, 14, 14, 10).getTime();
const phase = (kind: "ramp_up" | "steady" | "step", from: number, to: number) => ({
  kind,
  window: { start: SINCE + from * MINUTE, end: SINCE + to * MINUTE },
});

const error = (code: string, message: string, failures: number, later: boolean) => ({
  code,
  message,
  failures,
  is_consequence: later,
});

type Symptom = Extract<NodeContent["kind"], { type: "symptom" }>;

/** The card with other findings on it. */
function finding(title: string, change: Partial<Symptom>, without: number | null): CampaignBoard {
  const kind = node?.content.kind;
  if (!node || kind?.type !== "symptom" || !kind.measured) return campaign;
  const value = { type: "share", ratio: 412_000 } as const;
  const measured = {
    ...kind.measured,
    value,
    without_consequences: without === null ? null : ({ type: "share", ratio: without } as const),
  };
  const content = { ...node.content, title, body: "", kind: { ...kind, measured, ...change } };
  const nodes = { ...campaign.board.nodes, [node.id]: { ...node, content } };
  return { ...campaign, board: { ...campaign.board, nodes, links: {} } };
}

/** The same card, while the load generator had no memory left. */
function withoutMemory(before: CampaignBoard): CampaignBoard {
  const { nodes, links } = before.board;
  const all = Object.values(campaign.board.nodes);
  const file = all.find((one) => one?.content.kind.type === "evidence");
  const link = Object.values(campaign.board.links).find((one) => one?.from === file?.id);
  if (!node || !file || !link) return before;
  const memory = "The load generator had no memory left";
  const by = { type: "algorithm", name: "gallery", version: "1", started_by: null } as const;
  const [card, lines, wire] = ["gallery-memory", "gallery-lines", "gallery-wire"];
  return {
    ...before,
    board: {
      ...before.board,
      nodes: {
        ...nodes,
        [card]: { ...node, id: card, content: { ...node.content, title: memory } },
        [lines]: { ...file, id: lines, added: { ...file.added, by } },
      },
      links: { ...links, [wire]: { ...link, id: wire, from: lines, to: card } },
    },
  };
}

const STATES = {
  cascade: {
    name: "With what failed after it",
    campaign: finding(
      "Login fails",
      {
        affected: ["POST /login"],
        codes: [
          error("500", "Internal Server Error", 1_204, false),
          error("503", "Service Unavailable", 31, false),
          error("401", "Unauthorized", 5_012, true),
        ],
        cut_off: 30_000,
        phases: [phase("ramp_up", 0, 10), phase("steady", 10, 40)],
        consequences: [
          failure("GET /cart", 52, 0),
          failure("POST /checkout", 41, 1_204),
          failure("GET /receipt", 0, 1_245),
        ],
      },
      83_000,
    ),
  },
  memory: {
    name: "With trouble of the load generator",
    campaign: withoutMemory(finding("Login fails", { affected: ["POST /login"] }, null)),
  },
  forty: {
    name: "Forty names",
    campaign: finding(
      `${path(1)} and 39 more are slow`,
      {
        affected: FORTY.map(path),
        phases: [phase("step", 0, 10), phase("step", 10, 20), phase("step", 20, 30)],
        consequences: FORTY.map((number) => failure(`POST /order/${number}`, number * 3, number)),
      },
      null,
    ),
  },
  many: {
    name: "Two hundred failures",
    campaign: finding(
      "Login fails",
      {
        affected: ["POST /login"],
        consequences: Array.from({ length: 200 }, (_, index) =>
          failure(`POST /order/${index + 1}`, (index * 37) % 200, index),
        ),
      },
      null,
    ),
  },
  groups: {
    name: "Requests of user actions",
    campaign: finding(
      "Login fails",
      {
        affected: ["POST /login"],
        consequences: REQUESTS.map(({ id, name }, index) => {
          const one = failure(name, index % 4 === 3 ? 0 : (index * 37) % 200, index);
          one.element = id;
          return one;
        }),
      },
      null,
    ),
  },
  long: {
    name: "Long names",
    campaign: finding(
      `${LONG.slice(0, 80)} fails`,
      {
        affected: [1, 2, 3].map(long),
        phases: [phase("steady", 10, 40)],
        consequences: [failure(long(4), 12, 30), failure(long(5), 9, 0), failure(long(6), 0, 7)],
      },
      83_000,
    ),
  },
};
type State = keyof typeof STATES;
const OPTIONS = [
  { value: "client", name: "What the client reads" } as const,
  ...(["cascade", "memory", "forty", "many", "groups", "long"] as const).map((value) => ({
    value,
    name: STATES[value].name,
  })),
];

const cardOf = (state: State) =>
  lookAt(STATES[state].campaign)
    .flatMap(({ cards }) => cards)
    .find(({ id }) => id === node?.id);
const detailIn = (state: State) => detailOf(STATES[state].campaign, node?.id ?? "");

const nothing = () => {};

function Opened({ state }: { state: State }) {
  const ai = useWork();
  const detail = detailIn(state);
  if (!detail) return null;
  return (
    <CardPanel
      campaign={STATES[state].campaign}
      detail={detail}
      opened={{
        card: detail.id,
        tab: "evidence",
        file: null,
        at: null,
        row: null,
        byKey: false,
        time: 0,
      }}
      ai={ai}
      onOpen={nothing}
      onConnect={nothing}
      onCurve={() => {}}
      onFiles={nothing}
      edit={{ onRight: nothing, onChange: nothing }}
      onEditProblem={nothing}
      onDecide={nothing}
      onClose={() => {
        toast({ message: "Closed" });
      }}
    />
  );
}

/** The card, the opened card, and what the client would read, for one symptom at a time. */
export function Symptoms() {
  const [state, setState] = useState<State | "client">("client");
  const [open, setOpen] = useState(false);
  const of = state === "client" ? "cascade" : state;
  const card = cardOf(of);
  const detail = detailIn(of);
  if (!card || !detail) return null;
  return (
    <BoardBackend value={fake}>
      <Choice
        label="What was found"
        options={OPTIONS}
        chosen={state}
        onChoose={(next) => {
          setState(OPTIONS.find(({ value }) => value === next)?.value ?? "client");
        }}
      />
      <div className="board flex items-start justify-between gap-4 overflow-hidden rounded-l">
        <div className="pb-14">
          <Card card={card} id={cardElementId(card.id)} />
        </div>
        <div className={state === "client" ? "" : "flex h-150"}>
          {state === "client" ? null : <Opened key={state} state={state} />}
        </div>
      </div>
      <div>
        <Button
          onClick={() => {
            setOpen(true);
          }}
        >
          Fan out what failed
        </Button>
      </div>
      {state === "client" ? <Shown detail={detail} links={[]} /> : null}
      {open ? (
        <Fan
          byKey
          detail={detail}
          elements={state === "groups" ? SHOP : []}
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
