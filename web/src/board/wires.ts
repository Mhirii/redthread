/* Draws the threads and links of a board. It lives outside React, because it follows the camera. */
import { PIN } from "../theme/sizes";
import type { Point } from "./arrange";
import { labelOf, levelOf, type View } from "./camera";
import type { HungThread } from "./hanging";
import { flatPath, hanging, hangingPath, pinsOf, spotOf, type Stand } from "./paths";
import type { QuietLink, Thread } from "./threads";

export type Scene = {
  stands: ReadonlyMap<string, Stand>;
  /** Which problem a card is in. */
  problemOf: (card: string) => string | undefined;
  threads: readonly Thread[];
  quiet: readonly QuietLink[];
  /** The card that shows its links. */
  current: string | null;
};

/** What draws hanging threads, once it is loaded. */
type Hangs = {
  set: (threads: readonly HungThread[], fresh: ReadonlySet<string>) => void;
  look: (view: View) => void;
  show: (on: boolean) => void;
};

function shape(name: "path" | "circle", parts: Record<string, string | number>) {
  const element = document.createElementNS("http://www.w3.org/2000/svg", name);
  for (const [part, value] of Object.entries(parts)) element.setAttribute(part, String(value));
  return element;
}

export class Wires {
  /** One under the cards and one over them, both on the board itself. */
  #under: SVGSVGElement | null = null;
  #over: SVGSVGElement | null = null;
  #hangs: Hangs | null = null;
  /** No pins. The threads run from the edge of one card to the edge of the other. */
  #plain = false;
  /** Where everything stands, and the same with what is held now. */
  #base: Scene | null = null;
  #scene: Scene | null = null;
  #carried: { cards: readonly string[]; by: Point } | null = null;
  #view: View = { x: 0, y: 0, zoom: 1 };
  /** Threads that were there before. Null until the first look at the board. */
  #known: Set<string> | null = null;

  under = (element: SVGSVGElement | null) => {
    this.#under = element;
    this.#draw();
  };

  over = (element: SVGSVGElement | null) => {
    this.#over = element;
    this.#draw();
  };

  /** From now on this one draws the hanging threads, or nobody does and they are plain curves. */
  hangOn(hangs: Hangs | null) {
    this.#hangs = hangs;
    hangs?.look(this.#view);
    this.#hang(new Set());
    this.#draw();
  }

  /** Whether the theme has pins to hang a thread from. */
  pinless(plain: boolean) {
    this.#plain = plain;
    this.#draw();
  }

  set(scene: Scene) {
    this.#base = scene;
    this.#stand();
    const known = this.#known;
    const ids = scene.threads.map(({ id }) => id);
    this.#known = new Set(ids);
    this.#hang(new Set(known ? ids.filter((id) => !known.has(id)) : []));
    this.#draw();
  }

  /** One card is held this far from where it stands, and its threads follow. */
  carry(cards: readonly string[], by: Point) {
    this.#carried = by.x === 0 && by.y === 0 ? null : { cards, by };
    this.#stand();
    this.#hang(new Set());
    this.#draw();
  }

  #stand() {
    const scene = this.#base;
    const carried = this.#carried;
    if (!scene || !carried) {
      this.#scene = scene;
      return;
    }
    const { x, y } = carried.by;
    const stands = new Map(scene.stands);
    for (const card of carried.cards) {
      const stand = scene.stands.get(card);
      if (!stand) continue;
      const { box, inProblem } = stand;
      stands.set(card, {
        ...stand,
        box: { ...box, x: box.x + x, y: box.y + y },
        inProblem: { ...inProblem, x: inProblem.x + x, y: inProblem.y + y },
      });
    }
    this.#scene = { ...scene, stands };
  }

  look(view: View) {
    const before = this.#view;
    this.#view = view;
    this.#hangs?.look(view);
    // The cards only move while zooming far out.
    const stays = levelOf(before.zoom) === levelOf(view.zoom);
    if (stays && (levelOf(view.zoom) !== "far" || before.zoom === view.zoom)) return;
    this.#draw();
  }

  /** Those inside a problem. One into another problem would cross what stands between. */
  #inside(scene: Scene) {
    return scene.threads.filter(
      ({ cause, effect }) => scene.problemOf(cause) === scene.problemOf(effect),
    );
  }

  #hung(scene: Scene): HungThread[] {
    return this.#inside(scene).flatMap(({ id, cause, effect, step }) => {
      const [from, to] = [scene.stands.get(effect), scene.stands.get(cause)];
      if (!from || !to) return [];
      return [
        { id, ends: [effect, cause], hanging: hanging(spotOf(from, null), spotOf(to, null)), step },
      ];
    });
  }

  #hang(fresh: ReadonlySet<string>) {
    if (this.#scene) this.#hangs?.set(this.#hung(this.#scene), fresh);
  }

  #draw() {
    const scene = this.#scene;
    if (!scene) return;
    const { zoom } = this.#view;
    const isFar = levelOf(zoom) === "far";
    this.#hangs?.show(!isFar);
    const flat = (from: string, to: string) => {
      const [one, other] = [scene.stands.get(from), scene.stands.get(to)];
      const label = isFar ? labelOf(zoom) : null;
      return one && other ? flatPath(spotOf(one, label), spotOf(other, label)) : "";
    };
    const thread = ({ id, cause, effect }: Thread) =>
      shape("path", {
        class: "thread",
        "data-thread": id,
        d: flat(effect, cause),
      });
    const touches = (one: string, other: string) =>
      one === scene.current || other === scene.current;
    const inside = this.#inside(scene);

    this.#under?.replaceChildren(
      ...scene.quiet
        .filter(({ from, to }) => touches(from, to))
        .map(({ from, to, tone, line }) =>
          shape("path", {
            class: "quiet-link",
            "data-tone": tone,
            "data-line": line,
            d: flat(from, to),
          }),
        ),
      ...scene.threads
        .filter((one) => !inside.includes(one) && touches(one.cause, one.effect))
        .map(thread),
    );
    if (isFar || this.#plain) this.#over?.replaceChildren(...inside.map(thread));
    else this.#over?.replaceChildren(...(this.#hangs ? [] : this.#pinned(scene)));
  }

  /** Threads as plain curves between their pins. */
  #pinned(scene: Scene) {
    const hung = this.#hung(scene);
    const cards = [...pinsOf(hung).values()];
    return [
      ...hung.map((one) =>
        shape("path", { class: "thread", "data-thread": one.id, d: hangingPath(one.hanging) }),
      ),
      ...cards.flatMap(({ left, right }) =>
        left && right
          ? [shape("path", { class: "thread", d: `M${left.x} ${left.y}L${right.x} ${right.y}` })]
          : [],
      ),
      ...cards.flatMap(({ left, right }) =>
        [left, right].flatMap((pin) =>
          pin
            ? [
                shape("circle", { class: "pin", cx: pin.x, cy: pin.y, r: PIN.radius }),
                shape("circle", {
                  class: "pin-shine",
                  cx: pin.x + PIN.shineAt,
                  cy: pin.y + PIN.shineAt,
                  r: PIN.shine,
                }),
              ]
            : [],
        ),
      ),
    ];
  }
}
