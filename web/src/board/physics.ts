/* The other side of crates/physics. Only numbers cross over, so there are no bindings to write. */
import address from "virtual:physics";

export type Physics = {
  memory: WebAssembly.Memory;
  /** Of each rope. */
  points: () => number;
  add: (x1: number, y1: number, x2: number, y2: number, length: number) => number;
  remove: (rope: number) => void;
  hang: (rope: number, x1: number, y1: number, x2: number, y2: number, length: number) => void;
  settle: (rope: number) => void;
  /** Ropes that nobody sees wait. */
  see: (rope: number, seen: boolean) => void;
  moves: (rope: number) => number;
  /** Lets milliseconds pass. Zero once everything rests. */
  pass: (time: number) => number;
  positions: () => number;
};

export async function loadPhysics(): Promise<Physics> {
  const { instance } = await WebAssembly.instantiateStreaming(fetch(address));
  // oxlint-disable-next-line typescript/no-unsafe-type-assertion -- WASM has no types, and lib.rs is the list
  return instance.exports as Physics;
}
