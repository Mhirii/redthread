import { expect, test } from "vitest";

import type { RowToFetch } from "../generated/RowToFetch";
import { listAsText } from "./ToFetch";

const START = Date.UTC(2026, 2, 4, 12, 0);
const row: RowToFetch = {
  kind: "server_metrics",
  text: "",
  run: "3",
  time: { from: START, to: START + 900_000 },
  compare: { run: "3", time: { from: START - 900_000, to: START } },
  why: [{ kind: "no_cause_yet", title: "Login fails" }],
  already_here: [],
};

test("the copied list says what, when, in which timezone and why", () => {
  const copied = listAsText([row], "Checkout Q3", () => "Stress");
  const zone = Intl.DateTimeFormat().resolvedOptions().timeZone;
  expect(copied).toContain("Checkout Q3");
  expect(copied).toContain("1. Metrics of the servers");
  expect(copied).toContain("Test: Stress");
  expect(copied).toMatch(/Time: Mar 4, 2026, \d\d:\d\d to \d\d:\d\d/u);
  expect(copied.split(`(${zone})`)).toHaveLength(3);
  expect(copied).toContain("Login fails");
});
