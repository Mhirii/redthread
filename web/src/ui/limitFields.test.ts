import { expect, test } from "vitest";

import type { Slas } from "../generated/analysis/Slas";
import { FIELDS, inputName, NO_LIMITS, slasIn, written } from "./limitFields";

/** The example of docs/pipeline.md. */
const EXAMPLE: Slas = {
  default: { average: 1_000, percentiles: { 90: 2_000 }, error_rate: 10_000 },
  overrides: {
    Checkout: { average: null, percentiles: { 90: 3_000, 95: 4_000 }, error_rate: null },
  },
};

function typed(values: Record<string, string>) {
  const form = new FormData();
  for (const [name, value] of Object.entries(values)) form.set(name, value);
  return form;
}

test("limits stand in the fields and are read back the same", () => {
  const form = new FormData();
  const all = written(EXAMPLE.default);
  for (const field of FIELDS) form.set(inputName("all", field), all[field]);
  Object.entries(EXAMPLE.overrides).forEach(([name, limits], row) => {
    form.set(inputName(row, "name"), name);
    for (const field of FIELDS) form.set(inputName(row, field), written(limits)[field]);
  });
  expect(form.get("all.failed")).toBe("1");
  expect(form.get("0.others")).toBe("p95: 4000");
  expect(slasIn(form, [0])).toEqual({ slas: EXAMPLE, wrong: new Map() });
});

test("one limit is enough, and none is not", () => {
  const { slas, wrong } = slasIn(typed({ "all.failed": "0,5" }), []);
  expect(slas).toEqual({ default: { ...NO_LIMITS, error_rate: 5_000 }, overrides: {} });
  expect(wrong.size).toBe(0);
  expect(slasIn(typed({}), []).wrong).toEqual(new Map([["all.average", "none"]]));
  const own = slasIn(typed({ "3.name": "Pay", "3.others": "p99: 1,500" }), [3]);
  expect(own.wrong.size).toBe(0);
  expect(own.slas.overrides).toEqual({ Pay: { ...NO_LIMITS, percentiles: { 99: 1_500 } } });
});

/** The same time as every limit in time. */
const saved = (time: string) =>
  slasIn(typed({ "all.average": time, "all.p90": time, "all.others": `p95: ${time}` }), []);

test("a time can have a unit", () => {
  const plain = saved("5000");
  expect(plain.slas.default).toEqual({
    ...NO_LIMITS,
    average: 5_000,
    percentiles: { 90: 5_000, 95: 5_000 },
  });
  for (const time of ["5 s", "5s", "5,0 s", "5000 ms", "5,000ms"])
    expect(saved(time)).toEqual(plain);
  expect(saved("1.1 s").slas.default.average).toBe(1_100);
  expect(saved("2 min").slas.default.average).toBe(120_000);
  for (const time of ["5 h", "s", "0 s", "0.0001 s"]) expect(saved(time).wrong.size).toBe(3);
});

test("what can't be read is said at its field", () => {
  const form = typed({
    "all.average": "0,5",
    "all.p90": "fast",
    "all.failed": "101",
    "all.others": "p90: 5",
    "0.name": "Pay",
    "0.p90": "5",
    "1.name": " Pay ",
    "1.p90": "5",
    "2.name": "Search",
  });
  expect([...slasIn(form, [0, 1, 2]).wrong]).toEqual([
    ["all.average", "average"],
    ["all.p90", "p90"],
    ["all.failed", "failed"],
    ["all.others", "others"],
    ["1.name", "name"],
    ["2.average", "none"],
  ]);
  for (const others of ["95", "p95", "p0: 5", "p101: 5", "p95: 5, p95: 6"])
    expect(slasIn(typed({ "all.others": others }), []).wrong.get("all.others")).toBe("others");
});
