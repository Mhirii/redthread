/* What a symptom that an algorithm found says, on its card and opened. */
import { renderToStaticMarkup } from "react-dom/server";
import { expect, test } from "vitest";

import type { CampaignBoard } from "../api/board";
import { checkout } from "../api/fake/checkout";
import type { Actor } from "../generated/board/Actor";
import type { Consequence } from "../generated/board/Consequence";
import type { NodeKind } from "../generated/board/NodeKind";
import type { PhaseKind } from "../generated/board/PhaseKind";
import { text } from "../text/en";
import { Card } from "./Card";
import { detailOf } from "./detail";
import { eventsOf } from "./history";
import { lookAt } from "./look";
import { Facts } from "./PanelEvidence";
import { Shown } from "./Shown";

const DETECTOR: Actor = { type: "algorithm", name: "incidents", version: "1", started_by: null };
const at = (hour: number, minute: number) => new Date(2026, 8, 14, hour, minute).getTime();
const phase = (kind: PhaseKind, from: number, to: number) => ({
  kind,
  window: { start: at(14, from), end: at(14, to) },
});
const failure = (name: string, failed: number, skipped = 0): Consequence => ({
  element: null,
  name,
  failed_samples: failed,
  skipped_samples: skipped,
  via: [],
});
type Symptom = Extract<NodeKind, { type: "symptom" }>;

/** A demo board where one symptom holds something else. */
function found(change: Partial<Symptom>, by: Actor = DETECTOR) {
  const campaign: CampaignBoard = structuredClone(checkout());
  const node = Object.values(campaign.board.nodes).find(
    (one) => one?.content.kind.type === "symptom",
  );
  const kind = node?.content.kind;
  if (!node || kind?.type !== "symptom") throw new Error("no symptom");
  node.added = { ...node.added, by };
  node.suggested_by = null;
  node.content = { ...node.content, title: "Login fails", body: "" };
  node.content.kind = {
    ...kind,
    measured: {
      metric: "errors",
      value: { type: "share", ratio: 412_000 },
      limit: { type: "share", ratio: 10_000 },
      per_run: [],
      without_consequences: { type: "share", ratio: 83_000 },
    },
    consequences: [],
    ...change,
  };
  const look = lookAt(campaign)
    .flatMap(({ cards }) => cards)
    .find(({ id }) => id === node.id);
  const detail = detailOf(campaign, node.id);
  if (!look || !detail) throw new Error("no card");
  return { campaign, look, detail };
}

const FORTY = Array.from({ length: 40 }, (_, index) => `GET /items/${index + 1}`);
const words = text.board.panel;

test("the card says who found it, what it is about, and the number without what followed", () => {
  const { look } = found({ affected: ["POST /login"], phases: [phase("steady", 10, 50)] });
  const card = renderToStaticMarkup(<Card card={look} />);
  for (const line of [
    "41.2%",
    "8.3% without what failed after it",
    ">POST /login<",
    ">Steady load<",
    ">Found by Redthread<",
  ]) {
    expect(card).toContain(line);
  }
  expect(look.sentence).toMatch(
    /8\.3% without what failed after it\. POST \/login\. Steady load\. Found by Redthread\./,
  );
});

test("a card about forty requests names one and counts the others, and opened it names all", () => {
  const { look, detail } = found({
    affected: FORTY,
    phases: [phase("ramp_up", 0, 10), phase("step", 10, 20), phase("step", 20, 30)],
  });
  expect(look.about).toEqual({ names: "GET /items/1 and 39 more", phases: "Ramp-up, Step" });
  const facts = renderToStaticMarkup(<Facts detail={detail} />);
  for (const name of FORTY) expect(facts).toContain(`>${name}<`);
  expect(detail.phases.map(({ name, from, to }) => [name, from, to])).toEqual([
    ["Ramp-up", "14:00", "14:10"],
    ["Step", "14:10", "14:20"],
    ["Step", "14:20", "14:30"],
  ]);
});

test("what an AI found keeps saying so, and a person has a name", () => {
  const symptom = { affected: ["POST /login"] };
  expect(found(symptom).detail.makers).toBe("Found by Redthread");
  const ai = found(symptom, { type: "agent", name: "assistant", on_behalf_of: "someone" });
  expect(ai.detail).toMatchObject({ makers: "Found by AI", byRobot: true });
  expect(ai.look.foundBy).toBeNull();
  const { me } = checkout();
  const mine = found(symptom, { type: "person", user: me });
  expect(mine.detail).toMatchObject({ makers: words.you, byRobot: false });
  expect(mine.look.foundBy).toBeNull();
});

test("the history says Redthread for an algorithm, and AI for an AI", () => {
  const { campaign } = found({});
  const agent: Actor = { type: "agent", name: "assistant", on_behalf_of: campaign.me };
  const entries = [DETECTOR, agent].map((who, number) => ({
    number,
    who,
    at: at(14, number),
    what: { type: "added" as const },
  }));
  expect(eventsOf(campaign, entries).map(({ who }) => who)).toEqual(["AI", "Redthread"]);
});

test("requests that never ran have a column only when there are some", () => {
  const some = found({
    consequences: [failure("GET /cart", 52), failure("GET /receipt", 0, 1245)],
  });
  expect(some.detail.failed).toEqual([
    { id: "0", name: "GET /cart", count: 52 },
    { id: "1", name: "GET /receipt", count: 0, skipped: 1245 },
  ]);
  const table = renderToStaticMarkup(<Facts detail={some.detail} />);
  expect(table).toContain(words.skipped);
  expect(table).toContain(">1,245<");
  const { detail } = found({ consequences: [failure("GET /cart", 52)] });
  expect(renderToStaticMarkup(<Facts detail={detail} />)).not.toContain(words.skipped);
});

test("the client is shown the same before it is published", () => {
  const { detail } = found({ affected: ["POST /login"], phases: [phase("steady", 10, 50)] });
  const shown = renderToStaticMarkup(<Shown detail={detail} links={[]} />);
  expect(shown).toContain("8.3% without what failed after it");
  expect(shown).toContain(">POST /login<");
  expect(shown).toContain(">Steady load<");
  expect(shown).toContain(">, which ran from 14:10 to 14:50<");
});

test("the card names the first error, and opened it has all of them", () => {
  const { look, detail } = found({
    codes: [
      { code: "500", message: "Internal Server Error", failures: 1_204, is_consequence: false },
      { code: "", message: "", failures: 3, is_consequence: false },
      { code: "401", message: "Unauthorized", failures: 5_000, is_consequence: true },
    ],
    cut_off: 30_000,
  });
  expect(look.error).toBe("Error 500");
  expect(renderToStaticMarkup(<Card card={look} />)).toContain(">Error 500<");
  const facts = renderToStaticMarkup(<Facts detail={detail} />);
  const [first = "", later = ""] = facts.split(`aria-label="${words.codes.later}"`);
  for (const line of [
    "500",
    "Internal Server Error",
    "1,204",
    words.codes.none,
    "Cut off after 30 s",
  ])
    expect(first).toContain(`>${line}<`);
  for (const line of ["401", "Unauthorized", "5,000"]) expect(later).toContain(`>${line}<`);
});

const failed = (message: string) => {
  const code = { code: "200", message, failures: 12, is_consequence: false };
  return found({ codes: [code] }).look.error;
};

test("a failed check of the script is no error of the server", () => {
  expect(failed("Test failed: text expected to contain /Welcome/")).toBe(
    "Test failed: text expected to contain /Welcome/",
  );
  expect(failed("OK")).toBeNull();
});

test("a card without any of it looks as before", () => {
  const { look, detail } = found({ measured: null });
  expect(look).toMatchObject({ without: null, about: null, error: null, foundBy: null });
  const card = renderToStaticMarkup(<Card card={look} />);
  expect(card).not.toContain("card-foot");
  const facts = renderToStaticMarkup(<Facts detail={detail} />);
  expect(facts).not.toContain(words.affected);
  expect(facts).not.toContain(words.phases.title);
});

test("the opened card starts with a few of many names, and the client reads all of them", () => {
  const { detail } = found({ affected: FORTY });
  const names = (facts: string) => FORTY.filter((name) => facts.includes(`>${name}<`)).length;
  const short = renderToStaticMarkup(<Facts short detail={detail} />);
  expect(names(short)).toBe(3);
  expect(short).toContain(`>${words.showAll}<`);
  expect(names(renderToStaticMarkup(<Shown detail={detail} links={[]} />))).toBe(40);
});
