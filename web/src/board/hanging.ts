/* Threads that hang and sway: the ropes of crates/physics, drawn by PixiJS on a canvas over the
   cards. Loaded only when it is needed. It asks for frames only while something moves. */
// Must come first: our content policy lets nothing write code while it runs.
// oxlint-disable-next-line import/no-unassigned-import -- only changes PixiJS, and gives nothing
import "pixi.js/unsafe-eval";

import { Container, Graphics, Ticker, WebGLRenderer } from "pixi.js";

import { PIN, THREAD_SHADOW, THREAD_WIDTH } from "../theme/sizes";
import { BOARD_LANDS, SLOW_FRAMES, THREAD_DRAWS } from "../theme/times";
import type { Point } from "./arrange";
import type { View } from "./camera";
import { type Hanging, lengthOf, pinsOf } from "./paths";
import { loadPhysics } from "./physics";

export type HungThread = {
  id: string;
  /** The symptom's side first, which is where it starts to draw itself. */
  ends: [string, string];
  hanging: Hanging;
  step: number;
};

type Rope = {
  number: number;
  line: Graphics;
  thread: HungThread;
  /** When it draws itself, as parts of the whole. */
  from: number;
  to: number;
  /** Not yet where it comes to rest. That takes a moment, so only once someone sees it. */
  unsettled: boolean;
};

/** The threads that draw themselves now, and since when. */
type Drawing = { ids: Set<string>; since: number };

/** Of the time for one step, what the thread takes. The rest is for the string over the card. */
const HANGING_SHARE = 0.85;
const DONE = 1;

const between = (value: number, from: number, to: number) =>
  Math.min(1, Math.max(0, (value - from) / (to - from)));

/** Smooth through all points, as far as it is drawn already. */
function trace(line: Graphics, all: readonly Point[], share: number, below: number) {
  const [first] = all;
  if (!first) return;
  line.moveTo(first.x, first.y + below);
  const end = share * (all.length - 1);
  for (let index = 1; index <= Math.ceil(end); index += 1) {
    const [before, here, after] = [all[index - 1], all[index], all[index + 1]];
    if (!before || !here) break;
    const part = Math.min(1, end - index + 1);
    if (part < 1 || !after) {
      const x = before.x + (here.x - before.x) * part;
      const y = before.y + (here.y - before.y) * part;
      line.lineTo(x, y + below);
      break;
    }
    const isLast = index === all.length - 2 && share === 1;
    const to = isLast ? after : { x: (here.x + after.x) / 2, y: (here.y + after.y) / 2 };
    line.quadraticCurveTo(here.x, here.y + below, to.x, to.y + below);
    if (isLast) break;
  }
}

export type Hangs = Awaited<ReturnType<typeof hang>>;

export async function hang(host: HTMLElement, calm: boolean, onSlow: () => void) {
  const colour = (token: string) => getComputedStyle(host).getPropertyValue(token).trim();
  const red = colour("--thread");
  const pinRed = colour("--thread-pin");
  const shadow = colour("--thread-shadow");
  const shine = colour("--thread-shine");

  // PixiJS has a clock of its own, which would never stop.
  Ticker.system.autoStart = false;
  const renderer = new WebGLRenderer();
  const [physics] = await Promise.all([
    loadPhysics(),
    renderer.init({
      width: host.clientWidth,
      height: host.clientHeight,
      resolution: devicePixelRatio,
      autoDensity: true,
      antialias: true,
      backgroundAlpha: 0,
      skipExtensionImports: true,
    }),
  ]);
  host.append(renderer.canvas);

  const board = new Container();
  const lines = new Container();
  const pins = new Graphics();
  board.addChild(lines, pins);
  const points = physics.points();
  const ropes = new Map<string, Rope>();
  let view: View = { x: 0, y: 0, zoom: 1 };
  let shown = false;
  renderer.canvas.hidden = true;
  let drawing: Drawing | null = null;
  let asked = 0;
  /** The picture is behind, or something happened that may go on. */
  let stale = false;
  let watching = false;
  let last: number | null = null;
  let slowFrames = 0;

  function pointsOf({ number }: Rope): Point[] {
    // Read anew each time, since the memory moves when it grows.
    const all = new Float32Array(
      physics.memory.buffer,
      physics.positions() + number * points * 2 * Float32Array.BYTES_PER_ELEMENT,
      points * 2,
    );
    return Array.from({ length: points }, (_, index) => ({
      x: all[index * 2] ?? 0,
      y: all[index * 2 + 1] ?? 0,
    }));
  }

  function drawRope(rope: Rope, now: number) {
    const share = between(now, rope.from, rope.to);
    rope.line.clear();
    if (share === 0) return;
    const all = pointsOf(rope);
    trace(rope.line, all, share, THREAD_SHADOW.below);
    rope.line.stroke({
      color: shadow,
      alpha: THREAD_SHADOW.opacity,
      width: THREAD_SHADOW.width,
      cap: "round",
      join: "round",
    });
    trace(rope.line, all, share, 0);
    rope.line.stroke({ color: red, width: THREAD_WIDTH, cap: "round", join: "round" });
  }

  function disc({ x, y }: Point, radius: number, color: string, alpha = 1) {
    pins.circle(x, y, radius);
    const ink = { color, alpha };
    // oxlint-disable-next-line unicorn/no-array-fill-with-reference-type -- paints, and is no array
    pins.fill(ink);
  }

  /** A pin is there once the thread gets to it. */
  function drawPins(now: number) {
    pins.clear();
    const all = [...ropes.values()];
    const reached = all.filter(({ from }) => now >= from);
    for (const [card, places] of pinsOf(reached.map(({ thread }) => thread))) {
      const arrives = all.filter(({ thread }) => thread.ends[1] === card);
      const leaves = all.filter(({ thread }) => thread.ends[0] === card);
      const { left, right } = places;
      if (left && right) {
        // With more than one thread to a side, the first one brings it.
        const from = Math.max(0, Math.min(...arrives.map(({ to }) => to)));
        const to = Math.max(0, Math.min(...leaves.map((rope) => rope.from)));
        const share = to > from ? between(now, from, to) : 1;
        const comesLeft = arrives.some(({ thread }) => thread.hanging.sides[1] === "left");
        const [start, end] = comesLeft ? [left, right] : [right, left];
        pins
          .moveTo(start.x, start.y)
          .lineTo(start.x + (end.x - start.x) * share, start.y + (end.y - start.y) * share)
          .stroke({ color: red, width: THREAD_WIDTH, cap: "round" });
      }
      const isThere = (side: "left" | "right") =>
        arrives.some((rope) => rope.thread.hanging.sides[1] === side && now >= rope.to) ||
        leaves.some((rope) => rope.thread.hanging.sides[0] === side && now >= rope.from);
      for (const [side, place] of [
        ["left", left],
        ["right", right],
      ] as const) {
        if (!place || !isThere(side)) continue;
        const { x, y } = place;
        disc({ x, y: y + PIN.shadow }, PIN.radius, shadow, THREAD_SHADOW.opacity);
        disc(place, PIN.radius, pinRed);
        disc({ x: x + PIN.shineAt, y: y + PIN.shineAt }, PIN.shine, shine, PIN.shineOpacity);
      }
    }
  }

  /** Only ropes on the screen move. */
  function lookForRopes() {
    const [left, top] = [-view.x / view.zoom, -view.y / view.zoom];
    const right = left + host.clientWidth / view.zoom;
    const bottom = top + host.clientHeight / view.zoom;
    for (const rope of ropes.values()) {
      const { number, line, thread } = rope;
      const { start, end } = thread.hanging;
      const reach = lengthOf(thread.hanging) - Math.hypot(end.x - start.x, end.y - start.y) + 60;
      const seen =
        shown &&
        Math.max(start.x, end.x) + reach > left &&
        Math.min(start.x, end.x) - reach < right &&
        Math.max(start.y, end.y) + reach > top &&
        Math.min(start.y, end.y) - reach < bottom;
      line.visible = seen;
      physics.see(number, seen);
      if (seen && rope.unsettled) {
        rope.unsettled = false;
        physics.settle(number);
        drawRope(rope, DONE);
      }
    }
  }

  function paint() {
    board.position.set(view.x, view.y);
    board.scale.set(view.zoom);
    renderer.render(board);
  }

  function watchSpeed(time: number) {
    const took = last === null ? 0 : time - last;
    if (took > SLOW_FRAMES.pause || took < SLOW_FRAMES.each) slowFrames = 0;
    else slowFrames += 1;
    if (slowFrames >= SLOW_FRAMES.count) onSlow();
  }

  function frame(time: number) {
    asked = 0;
    watchSpeed(time);
    const passed = last === null ? 0 : time - last;
    const moving = [...ropes.values()].filter(({ number }) => physics.moves(number));
    const more = physics.pass(passed) !== 0;
    if (drawing) {
      // A frame can carry a time from just before.
      const now = Math.max(0, time - drawing.since) / THREAD_DRAWS;
      if (now >= DONE) finish();
      else {
        for (const id of drawing.ids) {
          const rope = ropes.get(id);
          if (rope) drawRope(rope, now);
        }
        drawPins(now);
      }
    }
    for (const rope of moving) if (!drawing?.ids.has(rope.thread.id)) drawRope(rope, DONE);
    if (stale || more || drawing) paint();
    const goesOn = watching || stale || more || drawing !== null;
    stale = false;
    watching = false;
    if (!goesOn) {
      last = null;
      return;
    }
    // The next one may have nothing to draw. It still tells how long this one took.
    last = time;
    asked = requestAnimationFrame(frame);
  }
  function redraw() {
    stale = true;
    if (!asked) asked = requestAnimationFrame(frame);
  }

  /** All of it is there. */
  function finish() {
    drawing = null;
    stale = true;
    for (const rope of ropes.values()) {
      Object.assign(rope, { from: -1, to: 0 });
      drawRope(rope, DONE);
    }
    drawPins(DONE);
  }

  /** Any key or click. */
  const skip = () => {
    if (!drawing) return;
    for (const id of drawing.ids) {
      const rope = ropes.get(id);
      if (rope) physics.settle(rope.number);
    }
    finish();
    redraw();
  };
  addEventListener("keydown", skip, true);
  addEventListener("pointerdown", skip, true);

  const resized = new ResizeObserver(() => {
    renderer.resize(host.clientWidth, host.clientHeight, devicePixelRatio);
    lookForRopes();
    // That emptied it, and the next frame would be too late.
    paint();
  });
  resized.observe(host);

  return {
    /** `fresh` are those that were just confirmed, and draw themselves. */
    set(threads: readonly HungThread[], fresh: ReadonlySet<string>) {
      const kept = new Set(threads.map(({ id }) => id));
      for (const [id, rope] of ropes) {
        if (kept.has(id)) continue;
        physics.remove(rope.number);
        rope.line.destroy();
        ropes.delete(id);
        drawing?.ids.delete(id);
      }
      const starting = calm ? [] : threads.filter(({ id }) => fresh.has(id) && !ropes.has(id));
      if (starting.length > 0) {
        if (drawing) finish();
        // After the seal has landed.
        const since = performance.now() + BOARD_LANDS;
        drawing = { ids: new Set(starting.map(({ id }) => id)), since };
      }
      const first = Math.min(...starting.map(({ step }) => step));
      const steps = Math.max(...starting.map(({ step }) => step)) - first + 1;
      for (const thread of threads) {
        const { start, end } = thread.hanging;
        const place = [start.x, start.y, end.x, end.y, lengthOf(thread.hanging)] as const;
        const known = ropes.get(thread.id);
        if (known) {
          known.thread = thread;
          physics.hang(known.number, ...place);
          known.unsettled ||= calm;
          drawRope(known, DONE);
          continue;
        }
        const line = new Graphics();
        lines.addChild(line);
        const starts = drawing?.ids.has(thread.id) ?? false;
        const from = starts ? (thread.step - first) / steps : -1;
        const to = starts ? (thread.step - first + HANGING_SHARE) / steps : 0;
        const number = physics.add(...place);
        // The others are where they belong. Only what is drawn now still falls.
        ropes.set(thread.id, { number, line, thread, from, to, unsettled: !starts });
      }
      drawPins(drawing ? 0 : DONE);
      lookForRopes();
      redraw();
    },
    look(now: View) {
      view = now;
      lookForRopes();
      // At once, or the threads would follow the cards one frame behind.
      paint();
      watching = true;
      if (!asked) asked = requestAnimationFrame(frame);
    },
    /** Far out they are plain curves, which this doesn't draw. */
    show(on: boolean) {
      if (shown === on) return;
      shown = on;
      renderer.canvas.hidden = !on;
      lookForRopes();
      redraw();
    },
    destroy() {
      cancelAnimationFrame(asked);
      removeEventListener("keydown", skip, true);
      removeEventListener("pointerdown", skip, true);
      resized.disconnect();
      for (const { number } of ropes.values()) physics.remove(number);
      board.destroy({ children: true });
      renderer.destroy({ removeView: true });
    },
  };
}
