import { expect, test } from "vitest";

import type { ElementRows } from "../generated/script/ElementRows";
import { above, press, type Step, stepsOf, visible } from "./steps";

/** `depth name` for each element, in the order of the script. */
function script(...lines: string[]) {
  const around: string[] = [];
  return stepsOf(
    lines.map((line): ElementRows => {
      const [depth = "", name = ""] = line.split(" ");
      const level = Number(depth);
      around[level] = name;
      return {
        element: {
          id: name,
          parent: level > 0 ? (around[level - 1] ?? null) : null,
          kind: "controller",
          name,
          enabled: true,
          is_user_action: false,
        },
        matched: 0,
        guessed: 0,
      };
    }),
  );
}

const small = script("0 plan", "1 login", "2 get", "2 post", "1 shop", "2 cart", "3 add", "0 end");
const names = (steps: readonly Step[]) => steps.map(({ element }) => element.name);
const named = (name: string) => {
  const step = small.byId.get(name);
  if (!step) throw new Error(name);
  return step;
};

test("each step knows its place", () => {
  expect(names(above(named("add")))).toEqual(["plan", "shop", "cart"]);
  const { level, place, number } = named("shop");
  expect([level, place, number]).toEqual([2, 2, 5]);
  expect(names(small.top)).toEqual(["plan", "end"]);
});

test("what is inside a closed step doesn't show", () => {
  expect(names(visible(small, new Set(["login", "cart"])))).toEqual([
    "plan",
    "login",
    "shop",
    "cart",
    "end",
  ]);
  // One closed inside another.
  expect(names(visible(small, new Set(["plan", "login"])))).toEqual(["plan", "end"]);
});

/** Where a key leads from a step, or what it opens or closes. */
const after = (key: string, name: string, closed: string[] = []) => {
  const shut = new Set(closed);
  const done = press(key, visible(small, shut), named(name), shut);
  if (!done) return null;
  return "go" in done ? done.go.element.name : `toggle ${done.toggle.element.name}`;
};

test("the keys of a tree", () => {
  expect(after("ArrowDown", "login")).toBe("get");
  expect(after("ArrowDown", "login", ["login"])).toBe("shop");
  expect(after("ArrowDown", "end")).toBe("end");
  expect(after("ArrowUp", "plan")).toBe("plan");
  expect(after("ArrowRight", "login")).toBe("get");
  expect(after("ArrowRight", "login", ["login"])).toBe("toggle login");
  expect(after("ArrowRight", "get")).toBeNull();
  expect(after("ArrowLeft", "login")).toBe("toggle login");
  expect(after("ArrowLeft", "login", ["login"])).toBe("plan");
  expect(after("ArrowLeft", "get")).toBe("login");
  expect(after("Home", "add")).toBe("plan");
  expect(after("End", "plan")).toBe("end");
  expect(after("PageDown", "get")).toBe("end");
  expect(after("a", "get")).toBeNull();
});
