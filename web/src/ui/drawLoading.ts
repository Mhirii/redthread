/* The screen while something big arrives: a stopwatch around an eye. It is drawn without React, so
   that it can show before React is there, and the same one stays until the page is ready. */
import { text } from "../text/en";
import { LOADING_IS_SLOW, LOADING_WAITS } from "../theme/times";
import { buttonLook } from "./buttonLook";

const MINUTES = 60;
const INNER = 40;

let screen: { box: HTMLElement; words: HTMLElement } | null = null;
let timers: number[] = [];

function shape(name: string, attributes: Record<string, string>, ...inside: Element[]) {
  const element = document.createElementNS("http://www.w3.org/2000/svg", name);
  for (const [key, value] of Object.entries(attributes)) element.setAttribute(key, value);
  element.append(...inside);
  return element;
}

function line(minute: number, from: number, to: number) {
  const angle = (minute / MINUTES) * 2 * Math.PI;
  const at = (radius: number) =>
    `${(100 + radius * Math.sin(angle)).toFixed(1)} ${(100 - radius * Math.cos(angle)).toFixed(1)}`;
  return shape("path", { d: `M${at(from)}L${at(to)}` });
}

/** One line per minute, as in the drawing of a campaign. No test is known yet, so these only look
 *  like response times. */
function drawing() {
  const minutes = Array.from({ length: MINUTES }, (_, minute) =>
    line(
      minute,
      INNER,
      INNER + 16 + 9 * Math.sin(minute / 4) ** 2 + 12 * Math.sin(minute * 2.4) ** 2,
    ),
  );
  const pen = { fill: "none", stroke: "currentColor", "stroke-linecap": "round" };
  const eye = { ...pen, "stroke-width": "0.8", transform: "translate(80 80) scale(2.5)" };
  return shape(
    "svg",
    { viewBox: "0 0 200 200", "aria-hidden": "true", class: "size-50" },
    shape("g", { ...pen, "stroke-width": "1", class: "opacity-45" }, ...minutes),
    shape(
      "g",
      { ...pen, "stroke-width": "2", class: "sweeping text-thread" },
      line(0, INNER, INNER + 44),
    ),
    shape(
      "g",
      eye,
      shape("path", { d: "M1.5 8S4 3.8 8 3.8 14.5 8 14.5 8 12 12.2 8 12.2 1.5 8 1.5 8Z" }),
      shape("circle", { cx: "8", cy: "8", r: "1.8" }),
    ),
  );
}

function paragraph(words: string, look: string) {
  const element = document.createElement("p");
  element.textContent = words;
  element.className = look;
  return element;
}

const stopTimers = () => {
  for (const timer of timers) clearTimeout(timer);
  timers = [];
};

/** Says what is being waited for. Work that is quicker than `wait` never shows it. */
export function showLoading(now: string, wait: number = LOADING_WAITS) {
  if (screen?.words.firstElementChild) {
    screen.words.firstElementChild.textContent = now;
    return;
  }
  hideLoading();
  const box = document.createElement("div");
  // A screen reader only reads what is added to a region it knows, so the region comes first.
  const words = document.createElement("div");
  words.role = "status";
  words.className = "grid gap-1 text-center";
  box.append(words);
  document.body.append(box);
  screen = { box, words };
  timers = [
    setTimeout(() => {
      box.className =
        "fixed inset-0 grid content-center justify-items-center gap-6 bg-surface-board p-6 text-on-board";
      box.prepend(drawing());
      words.append(paragraph(now, "title text-xl"));
    }, wait),
    setTimeout(() => {
      words.append(paragraph(text.loading.slow, "text-on-board-muted"));
    }, LOADING_IS_SLOW),
  ];
}

export function hideLoading() {
  stopTimers();
  screen?.box.remove();
  screen = null;
}

/** It won't arrive. The only way on is to load the page again. */
export function failLoading() {
  hideLoading();
  const box = document.createElement("main");
  box.className =
    "fixed inset-0 grid content-center justify-items-center gap-6 bg-surface-board p-6 text-on-board";
  const words = document.createElement("div");
  words.role = "alert";
  words.className = "grid gap-1 text-center";
  const title = document.createElement("h1");
  title.className = "title text-xl";
  title.textContent = text.loading.failed;
  words.append(title, paragraph(text.loading.failedHint, "text-on-board-muted"));
  const retry = document.createElement("button");
  retry.type = "button";
  retry.className = `cursor-pointer ${buttonLook("plain", "m")}`;
  // Safari's Tab key skips a button without it.
  retry.tabIndex = 0;
  retry.textContent = text.loading.retry;
  retry.addEventListener("click", () => {
    location.reload();
  });
  box.append(words, retry);
  document.body.append(box);
  screen = { box, words };
}
