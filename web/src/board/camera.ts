/* Where the board is looked at from. Plain functions: the camera itself lives in React Flow. */
import {
  LABEL_FAR,
  LABEL_MID,
  LABEL_MOST,
  LABEL_NARROW,
  CARD_WIDTH,
  FIT_BOTTOM,
  FIT_BOTTOM_MAP,
  FIT_PADDING,
  ZOOM_LEAST,
  ZOOM_LEVELS,
  ZOOM_MOST,
  ZOOM_TO_READ,
  ZOOM_TO_READ_LEAST,
} from "../theme/sizes";
import type { Box, Point } from "./arrange";

export type View = Point & { zoom: number };
export type Size = { width: number; height: number };
export type Level = "near" | "mid" | "far";

export function levelOf(zoom: number): Level {
  if (zoom < ZOOM_LEVELS.far) return "far";
  return zoom > ZOOM_LEVELS.mid ? "near" : "mid";
}

/** How much larger than at 100% a problem's name is drawn, so that it can still be read. */
export function labelOf(zoom: number): number {
  const level = levelOf(zoom);
  if (level === "near") return 1;
  const readable = LABEL_FAR / zoom;
  return level === "mid" ? Math.max(LABEL_MID, readable) : Math.min(LABEL_MOST, readable);
}

/** One card wide, with no room for a second one. */
export const isNarrow = (problem: { width: number }) => problem.width < 2 * CARD_WIDTH;

/** Up to where the name of this problem grows. */
export const labelMost = (problem: { width: number }) =>
  isNarrow(problem) ? LABEL_NARROW : LABEL_MOST;

/** So far out that only a problem's name can still be read. */
export const onlyNames = (zoom: number) => LABEL_FAR / zoom > LABEL_MOST;

export const within = (zoom: number) => Math.min(ZOOM_MOST, Math.max(ZOOM_LEAST, zoom));

/** What the tools take at the bottom of the screen. */
const bottomAt = (zoom: number) => (levelOf(zoom) === "far" ? FIT_BOTTOM : FIT_BOTTOM_MAP);

/** Shows all of a box, never larger than at 100%. */
export function fit(box: Box, screen: Size): View {
  const width = screen.width - 2 * FIT_PADDING;
  const zoomAbove = (bottom: number) =>
    within(Math.min(1, width / box.width, (screen.height - FIT_PADDING - bottom) / box.height));
  let zoom = zoomAbove(FIT_BOTTOM);
  // With no room for the map as well, it is shown just far enough away to do without.
  if (levelOf(zoom) !== "far") {
    zoom = Math.max(zoomAbove(FIT_BOTTOM_MAP), ZOOM_LEVELS.far - 0.001);
  }
  return {
    zoom,
    x: FIT_PADDING + (width - box.width * zoom) / 2 - box.x * zoom,
    // From the top, so that a small board doesn't hang in the middle of nothing.
    y: FIT_PADDING - box.y * zoom,
  };
}

export const middleOf = (box: Box): Point => ({
  x: box.x + box.width / 2,
  y: box.y + box.height / 2,
});

export const centreOn = (point: Point, zoom: number, screen: Size): View => ({
  zoom,
  x: screen.width / 2 - point.x * zoom,
  y: screen.height / 2 - point.y * zoom,
});

/** Zooms while one spot of the screen stays where it is. */
export function zoomAround(view: View, spot: Point, times: number): View {
  const zoom = within(view.zoom * times);
  const change = zoom / view.zoom;
  return {
    zoom,
    x: spot.x - (spot.x - view.x) * change,
    y: spot.y - (spot.y - view.y) * change,
  };
}

/** Where a spot of the board is on the screen. */
export const onScreen = (view: View, point: Point): Point => ({
  x: point.x * view.zoom + view.x,
  y: point.y * view.zoom + view.y,
});

/** Whether all of a box can be seen, clear of the tools below. */
export function sees(view: View, box: Box, screen: Size): boolean {
  const start = onScreen(view, box);
  return (
    start.x >= 0 &&
    start.y >= 0 &&
    start.x + box.width * view.zoom <= screen.width &&
    start.y + box.height * view.zoom <= screen.height - bottomAt(view.zoom)
  );
}

/** Shows a card with as many of those it is tied to as can still be read, the nearest first. Stays
 *  where it is when that shows them already. */
export function frameTied(card: Box, tied: readonly Box[], screen: Size, from: View | null): View {
  const room = {
    width: screen.width - 2 * FIT_PADDING,
    height: screen.height - FIT_PADDING - FIT_BOTTOM_MAP,
  };
  const zoomFor = (box: Box) => Math.min(room.width / box.width, room.height / box.height);
  const at = middleOf(card);
  const away = (box: Box) => Math.hypot(middleOf(box).x - at.x, middleOf(box).y - at.y);
  let shown = card;
  for (const box of tied.toSorted((a, b) => away(a) - away(b))) {
    const both = around([shown, box]);
    if (zoomFor(both) >= ZOOM_TO_READ_LEAST) shown = both;
  }
  const isNear = from !== null && levelOf(from.zoom) === "near";
  if (isNear && sees(from, shown, screen)) return from;
  const wanted = isNear ? from.zoom : ZOOM_TO_READ;
  const zoom = Math.max(ZOOM_TO_READ_LEAST, Math.min(wanted, zoomFor(shown)));
  const middle = middleOf(shown);
  return {
    zoom,
    x: screen.width / 2 - middle.x * zoom,
    y: FIT_PADDING + room.height / 2 - middle.y * zoom,
  };
}

export function around(boxes: readonly Box[]): Box {
  const x = Math.min(...boxes.map((box) => box.x));
  const y = Math.min(...boxes.map((box) => box.y));
  const right = Math.max(...boxes.map((box) => box.x + box.width));
  const bottom = Math.max(...boxes.map((box) => box.y + box.height));
  return { x, y, width: right - x, height: bottom - y };
}
