import assert from "node:assert/strict";
import { test } from "node:test";

import { message, problem } from "./tag-results.mjs";

const commit = "a".repeat(40);
const manual = { "fps targets on an old laptop": "passed", "Safari on a Mac": "not available" };
const good = message("v1.0.0", commit, ["clippy", "rust tests"], manual);

test("results written by the release command are accepted", () => {
  assert.equal(problem(good, commit), null);
});

for (const [what, text, on] of [
  ["no results", "Redthread v1.0.0", commit],
  ["results for another commit", good, "b".repeat(40)],
  ["a failed check", good.replace("clippy: passed", "clippy: failed"), commit],
  ["no automatic check", message("v1.0.0", commit, [], manual), commit],
  ["a missing manual check", good.replace(/- fps.*\n/, ""), commit],
  ["an unavailable old laptop", good.replace("laptop: passed", "laptop: not available"), commit],
]) {
  test(`a tag with ${what} is refused`, () => assert.notEqual(problem(text, on), null));
}
