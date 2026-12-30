import "@xyflow/react/dist/base.css";
import "../theme/board.css";
import "../theme/panel.css";

import { ReactFlow, ViewportPortal } from "@xyflow/react";
import {
  type DragEvent,
  type KeyboardEvent,
  type MouseEvent,
  type ReactNode,
  useEffect,
  useEffectEvent,
  useRef,
  useState,
} from "react";
import { useStore } from "zustand";

import type { CampaignBoard, Job } from "../api/board";
import type { Home } from "../generated/board/Home";
import type { Op } from "../generated/board/Op";
import { type Opened, useBoardState } from "../state/board";
import { chooseMotion, isUnanswered, motionStore } from "../state/motion";
import { fill, text } from "../text/en";
import { DRAG, ZOOM_LEAST, ZOOM_MOST, ZOOM_STEP } from "../theme/sizes";
import { Button } from "../ui/Button";
import { Choice } from "../ui/Choice";
import { Legend } from "../ui/Legend";
import { Search } from "../ui/Search";
import { Select } from "../ui/Select";
import { toast } from "../ui/toast";
import { TopBar } from "../ui/TopBar";
import { isFile, looseFiles, takesFiles } from "./adding";
import { AiTray } from "./AiTray";
import type { Box, Point } from "./arrange";
import { BoardMap } from "./BoardMap";
import {
  useActions,
  useBackend,
  useElements,
  useElementsAhead,
  useFinished,
  useWork,
} from "./backend";
import { around } from "./camera";
import { CardPanel } from "./CardPanel";
import { linkOp, type Way, waysBetween } from "./connect";
import { CornerTools } from "./CornerTools";
import { detailOf, titleOf } from "./detail";
import { Fan, useStackHover } from "./Fan";
import { ForYou } from "./ForYou";
import { KeysDialog } from "./KeysDialog";
import { newId } from "./ids";
import { decisionsOf, isBusy, isWaiting, isWorking, shortAnswer, tagsOf } from "./jobs";
import { withCardAt, withProblemAt } from "./landing";
import { type Heights, keepInPlace, layOut, sceneOf } from "./layout";
import { LinkingBar, WhichWay } from "./Linking";
import { EmptyBoard, NotLive, StandsStill } from "./Said";
import { fadedBy, type ProblemLook, runName } from "./look";
import { type Direction, nearest, nextProblem } from "./move";
import { LOOSE_TYPE, LooseFiles } from "./LooseFiles";
import { type BoardNode, CardTags, EditProblem, FadedCards, nodesOf, nodeTypes } from "./nodes";
import { type Asked, waitingOf } from "./proposals";
import { ReconcilePanel } from "./ReconcilePanel";
import { ReviewBar, saidOf } from "./ReviewBar";
import { connectedTo, linksOf } from "./threads";
import { Lands } from "./Lands";
import { RunStrip } from "./RunStrip";
import { useAdding, usePaste } from "./useAdding";
import { useCamera } from "./useCamera";
import { useDrag } from "./useDrag";
import { Landing, useLanding } from "./useLanding";
import { useMouseWheel } from "./useWheel";
import { usePull } from "./usePull";
import { useWires } from "./useWires";
import { Wires } from "./wires";
import { WhyNot } from "./WhyNot";

const words = text.board;

const ARROWS: Record<string, Direction> = {
  ArrowLeft: "left",
  ArrowRight: "right",
  ArrowUp: "up",
  ArrowDown: "down",
};
const STEPS: Record<string, Point> = {
  ArrowLeft: { x: -DRAG.step, y: 0 },
  ArrowRight: { x: DRAG.step, y: 0 },
  ArrowUp: { x: 0, y: -DRAG.step },
  ArrowDown: { x: 0, y: DRAG.step },
};
const NO_EDGES: never[] = [];
const NOWHERE: Box = { x: 0, y: 0, width: 0, height: 0 };
const ALL_RUNS = "all";
const MOST_IN_A_ROW = 8;
const LEGEND = (["symptom", "hypothesis", "root_cause", "recommendation", "change"] as const).map(
  (colour) => ({ colour, name: words.kinds[colour] }),
);

/** Also what the address holds, so that a link shows the same. */
export type Shown = { run: number | null; forYou: boolean };

type Props = {
  campaign: CampaignBoard;
  problems: ProblemLook[];
  /** How tall every card is. */
  heights: Heights;
  /** What the header says. The project's name without it. */
  title?: string | undefined;
  /** A word beside it. */
  mark?: string;
  /** Stands behind the runs: the way to a new one. */
  newRun?: ReactNode;
  /** Stands last: the way to the report. */
  report?: ReactNode;
  /** False while it can't hear of changes. */
  live?: boolean;
  /** Whether the whole test of the chosen run is above the board. */
  strip?: boolean;
  shown: Shown;
  onShow: (shown: Shown) => void;
};

const holdsFile = ({ dataTransfer: { types } }: DragEvent) =>
  types.includes("Files") || types.includes(LOOSE_TYPE);
const cardUnder = (target: EventTarget | null) =>
  target instanceof Element ? target.closest<HTMLElement>("[data-card]") : null;

const typing = (target: EventTarget | null) =>
  target instanceof Element && target.matches("input, textarea, select, [contenteditable]");

export function BoardScreen({
  campaign,
  problems,
  heights,
  title,
  mark,
  newRun,
  report,
  live,
  strip = false,
  shown,
  onShow,
}: Props) {
  const { parts } = useBackend();
  const { current, opened, fan, search, goTo, open, close, spread, find, linking, link } =
    useBoardState();
  const showTab = useBoardState(({ showTab: show }) => show);
  const { review, startReview, putOff, stopReview, reconciling, reconcile } = useBoardState();
  const { change, decide, takeBackReconcile, undo, redo } = useActions();
  const ai = useWork();
  const { work, ask, stop, connect } = ai;
  useFinished(work, campaign.board.seq, ({ request, result }) => {
    if (request.kind === "reconcile") {
      const count = String(work?.reconciled?.proposals.length ?? 0);
      return reconciling ? null : { line: fill(words.reconcile.finished, { count }) };
    }
    const failed = request.status === "failed";
    const line = failed ? words.ai.failed : words.ai.found;
    if (!request.target || !result) return null;
    const { id } = request.target;
    const said = fill(line, { card: titleOf(campaign, id), result: shortAnswer(result) });
    // Why there is no answer stands in the tray, not on the card.
    if (failed || opened?.card === id) return { line: said };
    const run = () => {
      open(id, { byKey: true });
      showTab("discussion");
    };
    return { line: said, action: { label: words.review.open, run } };
  });
  /** Which decision of Reconcile is open. */
  const [chosen, setChosen] = useState<string | null>(null);
  /** What was decided since, from the oldest. An undo comes back to it. */
  const [decided, setDecided] = useState<string[]>([]);
  const [reconcileByKey, setReconcileByKey] = useState(false);
  /** One answer at a time. */
  const deciding = useRef(false);
  const showButton = useRef<HTMLDivElement>(null);
  const isStillUnanswered = useStore(motionStore, isUnanswered);
  const [keysOpen, setKeysOpen] = useState(false);
  /** The suggestion that someone says why not to. */
  const [explaining, setExplaining] = useState<string | null>(null);
  /** Files are held over the board. */
  const [hasFile, setHasFile] = useState(false);
  const [choice, setChoice] = useState<{ card: string; ways: Way[] } | null>(null);
  const area = useRef<HTMLDivElement>(null);
  const over = useRef<HTMLElement | null>(null);
  const searchField = useRef<HTMLInputElement>(null);
  const before = layOut(problems, heights);
  const isEmpty = problems.length === 0;
  const all = isEmpty ? NOWHERE : around(before.problems.map(({ box }) => box));
  const links = linksOf(campaign);
  const [wires] = useState(() => new Wires());
  // Taken apart as well, or the compiler takes all of `wires` for a ref.
  const { under, over: above } = wires;
  const camera = useCamera(all, (view) => {
    wires.look(view);
  });
  const withHome = (id: string, home: Home) =>
    keepInPlace(withCardAt(problems, id, home), heights, home.problem, before);
  // Taken apart, or the React Compiler skips this component and every key draws every card again.
  const { frame, canvas, percent, seen, place, ready, start, level, show } = camera;
  const { held, nudge, onPointerDown, onMouseDownCapture, wasDrag } = useDrag({
    placed: before,
    zoom: camera.zoomNow,
    version: campaign.board.seq,
    onCarry: (cards, by) => {
      wires.carry(cards, by);
    },
    onDrop: async (now) => {
      if (now.type === "problem") {
        const { id, place: to } = now;
        return change([{ type: "place_problem", id, place: to }], words.moved.problem);
      }
      if (!now.home) {
        toast({ message: words.moved.nowhere });
        return false;
      }
      const { id, home } = now;
      const stays = withHome(id, home).find((problem) => problem.id === home.problem)?.place;
      const had = problems.find((problem) => problem.id === home.problem)?.place;
      const move = { type: "move_node", id, home } as const;
      const keep = { type: "place_problem", id: home.problem, place: stays ?? null } as const;
      return change(stays && !had ? [move, keep] : [move], words.moved.card);
    },
  });
  // The others make room at once, and go back if it goes elsewhere.
  const moved = !held
    ? problems
    : held.type === "problem"
      ? withProblemAt(problems, held.id, held.place)
      : held.home
        ? withHome(held.id, held.home)
        : problems;
  const placed = layOut(moved, heights);
  const follows = held?.dropped === null;
  const isDropped = held?.type === "card" && typeof held.dropped === "number";
  const { lands, glides } = useLanding(placed, held !== null, isDropped ? held.id : null);
  // Its threads start from where it stood, and follow it from there.
  const stood = new Map(
    before.cards.flatMap((spot) =>
      follows && (spot.id === held.id || spot.problem === held.id) ? [[spot.id, spot]] : [],
    ),
  );
  const standing = { ...placed, cards: placed.cards.map((spot) => stood.get(spot.id) ?? spot) };
  const { host, low } = useWires(wires, sceneOf(standing, links, current));
  useMouseWheel(frame, camera.zoomAt);

  const run = campaign.runs.find(({ number }) => number === shown.run);
  const left = fadedBy(problems, { run: run?.id ?? null, forYou: shown.forYou, search });
  // Only the cards that fit can be reached while one is connected.
  const holding = hasFile || (linking !== null && isFile(campaign, linking));
  const fits = holding
    ? placed.cards.filter(({ card }) => card.state !== "suggested" && takesFiles(card.kind))
    : linking
      ? placed.cards.filter(({ id }) => "ways" in waysBetween(campaign, linking, id))
      : null;
  // Searching works as always, and a run doesn't hide what fits.
  const missed = fadedBy(problems, { run: null, forYou: false, search });
  const reachable =
    fits?.filter(({ id }) => !missed.has(id)) ?? placed.cards.filter(({ id }) => !left.has(id));
  const openedDetail = opened ? detailOf(campaign, opened.card) : null;
  const fanned = fan ? detailOf(campaign, fan.card) : null;
  const elements = useElements(campaign, fan?.card ?? current);
  const reach = useElementsAhead(campaign);
  const decisions = decisionsOf(campaign, work);
  const inReconcile = new Set(decisions.all.map(({ id }) => id));
  const suggestions = waitingOf(
    campaign,
    placed.cards.map(({ id }) => id),
  ).filter(({ id }) => !inReconcile.has(id));
  const toReview =
    review && suggestions.filter(({ id }) => review.all.includes(id) && !review.later.includes(id));
  const reviewed = toReview?.[0] ?? null;
  const decision =
    decided.flatMap((id) => decisions.waiting.find((one) => one.id === id) ?? [])[0] ??
    decisions.waiting.find(({ id }) => id === chosen) ??
    decisions.waiting[0] ??
    null;
  /** What A and D answer. */
  const asked = reviewed ?? (reconciling && !openedDetail ? decision : null);
  // The keys still reach what only fades beside the card that this is about.
  const subject = openedDetail?.id ?? asked?.card;
  const beside = subject ? connectedTo(subject, links) : null;
  const lit = fits && new Set([linking, ...reachable.map(({ id }) => id)]);
  const faded = lit
    ? new Set(placed.cards.flatMap(({ id }) => (lit.has(id) ? [] : [id])))
    : beside
      ? new Set([...left, ...placed.cards.flatMap(({ id }) => (beside.has(id) ? [] : [id]))])
      : left;
  const here = placed.cards.find(({ id }) => id === current);
  /** What someone asks for next takes the place of the opened card. */
  const showOnly = (next: Shown) => {
    close();
    onShow(next);
  };
  const waiting = placed.cards.filter(({ card }) => card.forYou).length;

  const cardWith = (id: string | undefined) => placed.cards.find((spot) => spot.id === id);
  const focusBoard = () => {
    canvas.current?.focus({ preventScroll: true });
  };
  const moveTo = (id: string | undefined) => {
    const card = cardWith(id);
    if (!card) return;
    goTo(card.id);
    camera.follow(card.box);
  };
  const read = (id: string | undefined) => {
    const card = cardWith(id);
    if (!card) return;
    goTo(card.id);
    camera.read(card.box);
    focusBoard();
  };
  const [added, setAdded] = useState<string | null>(null);
  const adding = useAdding({
    campaign,
    problems,
    onAdded: setAdded,
    onClosed: () => {
      // An opened card keeps the focus where it was.
      if (document.querySelector(".side-panel")) return false;
      focusBoard();
      return true;
    },
  });
  // Taken apart, or the compiler takes all of it for a ref.
  const { dialog, asking, addFiles, newCard, putOn, onPaste } = adding;
  usePaste(parts.files ? onPaste : null, opened?.card ?? null);
  const arrive = useEffectEvent(() => {
    if (!added) return;
    close();
    // First, because the focus goes to the first card when none is chosen.
    focusBoard();
    moveTo(added);
  });
  // As soon as it is on the board. Out of sight it is never drawn, so nothing measures it there.
  const arrived = cardWith(added ?? undefined)?.id ?? null;
  useEffect(() => {
    if (arrived) arrive();
  }, [arrived]);
  /** In the problem under this point, or else the one nearest to it. */
  const addAt = (point: Point | null) => {
    const distance = ({ x, y, width, height }: Box) =>
      point
        ? Math.hypot(
            Math.max(x - point.x, 0, point.x - x - width),
            Math.max(y - point.y, 0, point.y - y - height),
          )
        : 0;
    const [near] = placed.problems.toSorted((a, b) => distance(a.box) - distance(b.box));
    const ofCard = cardWith(current ?? undefined)?.card.runs?.[0];
    newCard(near?.problem.id ?? null, run?.id ?? ofCard ?? null);
  };
  const make = (way: Way) => {
    setChoice(null);
    const { from, to } = way;
    void change([linkOp(way, newId())], way.sentence);
    if (current !== from && current !== to) goTo(from);
  };
  /** Connects the one that was chosen first with this one. */
  const join = (id: string) => {
    if (!linking) return;
    if (isFile(campaign, linking)) {
      link(null);
      putOn(linking, id);
      return;
    }
    const found = waysBetween(campaign, linking, id);
    link(null);
    if ("refused" in found) {
      toast({ message: found.refused });
      return;
    }
    const [only, second] = found.ways;
    if (second) setChoice({ card: id, ways: found.ways });
    else if (only) make(only);
  };
  const startLink = (id: string) => {
    if (!campaign.board.nodes[id]) {
      toast({ message: words.connect.suggested });
      return;
    }
    let refused: string | null = null;
    for (const other of placed.cards) {
      if (other.id === id) continue;
      const found = waysBetween(campaign, id, other.id);
      if ("ways" in found) {
        link(id);
        return;
      }
      const { notYetCause } = words.connect;
      refused = found.refused === notYetCause ? notYetCause : (refused ?? found.refused);
    }
    // Rather than a board on which nothing can be pressed.
    toast({ message: refused ?? words.connect.never });
  };
  /** Outside React, because it changes with every step of the mouse. */
  const markOver = (target: EventTarget | null) => {
    const spot = cardUnder(target);
    const card = spot?.querySelector<HTMLElement>(".card:not([data-faded])") ?? null;
    if (card === over.current) return;
    // `delete` on its dataset would make the React Compiler skip all of this component.
    over.current?.removeAttribute("data-over");
    if (card) card.dataset["over"] = "";
    over.current = card;
  };
  const closePanel = () => {
    const inside = document.activeElement?.closest(".side-panel");
    close();
    if (inside) focusBoard();
  };
  const spreadOut = (id: string, byKey: boolean) => {
    const card = cardWith(id);
    if (!card?.card.stack) return;
    const deal = () => {
      spread({ card: id, byKey });
    };
    // One that was out of sight is drawn first, and measured a frame later.
    if (byKey && camera.follow(card.box, true)) {
      requestAnimationFrame(() => {
        requestAnimationFrame(deal);
      });
    } else deal();
  };
  const pull = usePull({
    onStart: startLink,
    onEnd: (card) => {
      if (card) join(card);
      else link(null);
    },
  });
  const { line } = pull;
  const hover = useStackHover((id) => {
    if (!fan && !linking) spreadOut(id, false);
  }, reach);
  const flyTo = ({ card }: Asked) => {
    // Some are about no card.
    if (!card) return;
    goTo(card);
    const box = cardWith(card)?.box;
    const bar = area.current?.querySelector(".review-bar")?.getBoundingClientRect();
    const bottom = area.current?.getBoundingClientRect().bottom ?? 0;
    if (box) camera.read(box, bar ? bottom - bar.top : 0);
  };
  // The panel takes its room first, and then the card is moved to where it can be seen.
  const reveal = useEffectEvent((card: Opened["card"]) => {
    const box = cardWith(card)?.box;
    if (reviewed?.card === card) flyTo(reviewed);
    else if (box) {
      const tied = openedDetail?.neighbours.flatMap(
        ({ card: other }) => cardWith(other)?.box ?? [],
      );
      camera.reveal(box, tied ?? []);
    }
  });
  const openedCard = opened?.card;
  useEffect(() => {
    if (openedCard) reveal(openedCard);
  }, [openedCard]);
  // An opened card comes back to the same one.
  const askedAt = asked?.card ? cardWith(asked.card)?.box : null;
  // Also when new cards push it away.
  const flown = asked && askedAt ? `${asked.id} ${askedAt.x} ${askedAt.y}` : null;
  const onAsked = useEffectEvent(() => {
    if (!asked) return;
    if (!openedDetail || openedDetail.id === asked.card) flyTo(asked);
    // Its buttons were those of the one before.
    if (reviewed && document.activeElement === document.body) focusBoard();
  });
  useEffect(() => {
    if (flown) onAsked();
  }, [flown]);
  const decideOn = async (one: Asked, accepted: boolean) => {
    if (deciding.current || (accepted && one.stale)) return;
    deciding.current = true;
    const order = decisions.waiting;
    const at = order.findIndex(({ id }) => id === one.id);
    const next = order[at + 1] ?? order[at - 1];
    const shows = accepted && one.what === "publish";
    // It was opened to decide on this one, or goes away with it.
    const closes = opened !== null && (reviewed !== null || !accepted);
    const inside = document.activeElement?.closest(".side-panel");
    const onWhy = accepted
      ? undefined
      : () => {
          setExplaining(one.id);
        };
    const kept = await decide([one.id], accepted, saidOf(one, accepted), !shows, onWhy);
    deciding.current = false;
    if (!kept) return;
    if (closes) {
      close();
      if (inside) focusBoard();
    } else if (!reviewed) {
      setDecided((some) => [...some.filter((id) => id !== one.id), one.id]);
      if (next) setChosen(next.id);
    }
  };
  const later = ({ id }: Asked) => {
    closePanel();
    putOff(id);
  };
  const decideOnRest = () => {
    const rest = decisions.waiting.filter(({ stale }) => !stale).map(({ id }) => id);
    void decide(rest, true, fill(words.reconcile.allAccepted, { count: String(rest.length) }));
  };
  const beginReview = () => {
    startReview(suggestions.map(({ id }) => id));
    focusBoard();
  };
  const isReviewed = toReview?.length === 0;
  const onReviewed = useEffectEvent(() => {
    const { length } = suggestions.filter(({ id }) => review?.all.includes(id));
    stopReview();
    camera.showAll();
    focusBoard();
    const { left: some, done } = words.review;
    toast({ message: length > 0 ? fill(some, { count: String(length) }) : done });
  });
  useEffect(() => {
    if (isReviewed) onReviewed();
  }, [isReviewed]);
  const stopJob = (job: Job) => {
    const { stopped, stoppedReconcile } = words.ai;
    const measured = job.request.kind === "reconcile" && work?.reconciled;
    void stop(job.request.id, measured ? stoppedReconcile : stopped);
  };
  /** What a person placed. The rest is always in rows. */
  const byHand: Op[] = problems.flatMap(({ id, place: own, cards }) => [
    ...(own ? [{ type: "place_problem", id, place: null } as const] : []),
    ...cards.flatMap((card) =>
      card.place
        ? [{ type: "move_node", id: card.id, home: { problem: id, place: null } } as const]
        : [],
    ),
  ]);
  const tidyUp = () => {
    const count = byHand.length;
    const { tidy } = words;
    toast({
      message: count === 1 ? tidy.stays : fill(tidy.stay, { count: String(count) }),
      actions: [
        {
          label: count === 1 ? tidy.moveIt : tidy.moveThem,
          run: () => void change(byHand, tidy.done),
        },
      ],
    });
  };
  const zoom = (closer: boolean) => {
    camera.zoom(closer ? ZOOM_STEP : 1 / ZOOM_STEP, here?.box);
  };

  /** One thing at a time, the topmost first. */
  const leave = () => {
    if (opened) closePanel();
    else if (review) {
      stopReview();
      focusBoard();
    } else if (reconciling) {
      reconcile(false);
      focusBoard();
    }
  };

  /** The keys that work while the board has the focus. */
  const onBoardKey = (event: KeyboardEvent) => {
    if (event.ctrlKey || event.metaKey) return;
    if (event.altKey) {
      const way = STEPS[event.key];
      if (!parts.change || !way || !here || level === "far") return;
      event.preventDefault();
      nudge(here.id, way);
      return;
    }
    // One thing at a time.
    if (event.key === "Escape") {
      if (linking) link(null);
      else if (search) find("");
      else leave();
    }
    if (event.key === "Enter" && here) {
      // Or it would also press the button that takes the focus.
      event.preventDefault();
      spread(null);
      if (linking) join(here.id);
      else open(here.id, { byKey: true });
    }
    if (parts.change && event.key.toLowerCase() === "c" && here && !linking) {
      event.preventDefault();
      startLink(here.id);
    }
    if (event.key.toLowerCase() === "f" && here && !linking) {
      event.preventDefault();
      spreadOut(here.id, true);
    }
    const direction = ARROWS[event.key];
    const page = event.key === "PageDown" ? 1 : event.key === "PageUp" ? -1 : null;
    if (!direction && !page) return;
    event.preventDefault();
    if (page) {
      const order = placed.problems.map(({ problem }) => problem.id);
      moveTo(nextProblem(order, here?.problem, page, reachable));
    } else if (direction) {
      moveTo(here ? nearest(here.box, direction, reachable) : reachable[0]?.id);
    }
  };

  /** The keys that work from anywhere on the page. */
  const onAnyKey = useEffectEvent((event: globalThis.KeyboardEvent) => {
    if (event.altKey || keysOpen || asking || explaining || fan || typing(event.target)) return;
    if (event.ctrlKey || event.metaKey) {
      // A dialog that asks something comes first.
      const question = document.querySelector('[role="alertdialog"]');
      if (!parts.change || event.key.toLowerCase() !== "z" || question) return;
      event.preventDefault();
      if (event.shiftKey) redo();
      else undo();
      return;
    }
    const actions: Record<string, () => void> = {
      "/": () => {
        searchField.current?.focus();
        // What is typed next replaces the last search.
        searchField.current?.select();
      },
      "?": () => {
        setKeysOpen(true);
      },
      "+": () => {
        zoom(true);
      },
      // The same key, without Shift.
      "=": () => {
        zoom(true);
      },
      "-": () => {
        zoom(false);
      },
      "0": camera.showAll,
    };
    if (parts.change) {
      actions["n"] = () => {
        addAt(camera.middle());
      };
    }
    const { activeElement } = document;
    // Nothing has the focus, so nothing else hears it.
    if (activeElement === document.body || activeElement?.closest(".review-bar")) {
      actions["escape"] = leave;
    }
    const elsewhere =
      activeElement?.closest("[role=listbox], [role=menu], [role=dialog]") ??
      document.querySelector("[role=alertdialog]");
    // Not for one that another card covers, and not again while a key is held down.
    const isSeen = !openedDetail || openedDetail.id === asked?.card;
    if (asked && isSeen && !elsewhere && !linking && !event.repeat) {
      // Someone looked at another card meanwhile, so it first comes back.
      const isAway = reviewed !== null && current !== reviewed.card;
      const comeBack = () => {
        flyTo(asked);
      };
      actions["a"] = () => {
        // Nobody can take that back, so the key only leads to its button.
        if (asked.what === "publish") showButton.current?.querySelector("button")?.focus();
        else void decideOn(asked, true);
      };
      actions["d"] = () => void decideOn(asked, false);
      if (reviewed) {
        actions["s"] = () => {
          later(reviewed);
        };
      }
      if (isAway) for (const key of ["a", "d", "s"]) if (actions[key]) actions[key] = comeBack;
    }
    const action = actions[event.key.toLowerCase()];
    if (!action) return;
    event.preventDefault();
    action();
  });
  useEffect(() => {
    const press = (event: globalThis.KeyboardEvent) => {
      onAnyKey(event);
    };
    addEventListener("keydown", press);
    return () => {
      removeEventListener("keydown", press);
    };
  }, []);

  // Constants of their own, so that they stay the same while someone types or moves.
  const nodes = nodesOf(placed, held);
  const onPaneClick = () => {
    link(null);
    goTo(null);
    close();
  };

  const onNodeClick = (event: MouseEvent, node: BoardNode) => {
    if (wasDrag()) return;
    if (linking) {
      if (node.type === "card" && node.id !== linking) join(node.id);
      return;
    }
    if (event.detail > 1) camera.goOn();
    else if (node.type === "problem") {
      onPaneClick();
      if (level !== "near") camera.showBox(node.data.box);
    } else if (event.target instanceof Element && event.target.closest(".stack")) {
      spreadOut(node.id, false);
    } else open(node.id, { byKey: false });
  };

  const name = title ?? campaign.project.name;
  const { reconcile: lines } = words;
  const reconcileJob = work?.jobs.find((job) => job.request.kind === "reconcile" && isWaiting(job));
  const isReconciling = reconcileJob !== undefined && isWorking(reconcileJob);
  const openDecisions = decisions.waiting.length;
  const newRuns = work && !isBusy(reconcileJob, work) ? work.news.length : 0;
  const reconcileName = isReconciling
    ? lines.running
    : newRuns > 0
      ? newRuns === 1
        ? lines.countOne
        : fill(lines.count, { count: String(newRuns) })
      : openDecisions > 0
        ? fill(lines.left, { count: String(openDecisions) })
        : reconcileJob
          ? lines.waits
          : work?.reconciled && decisions.all.length === 0
            ? lines.title
            : lines.upToDate;
  const runs = [
    { value: ALL_RUNS, name: words.allRuns },
    ...campaign.runs.map((one) => ({ value: String(one.number), name: runName(one) })),
  ];
  // More than that have no room in a row.
  const Runs = runs.length > MOST_IN_A_ROW ? Select : Choice;
  const runChoice = {
    label: words.runs,
    options: runs,
    chosen: run ? String(run.number) : ALL_RUNS,
    onChoose: (value: string) => {
      showOnly({ ...shown, run: value === ALL_RUNS ? null : Number(value) });
    },
  };
  return (
    <div
      onDragOver={(event) => {
        if (!holdsFile(event)) return;
        // Also where it can't be dropped, or the browser would leave the page and open the file.
        event.preventDefault();
        if (!parts.files) {
          event.dataTransfer.dropEffect = "none";
          return;
        }
        setHasFile(true);
        markOver(event.target);
      }}
      onDragLeave={(event) => {
        const to = event.relatedTarget;
        if (to instanceof globalThis.Node && event.currentTarget.contains(to)) return;
        setHasFile(false);
        markOver(null);
      }}
      onDrop={(event) => {
        if (!holdsFile(event)) return;
        event.preventDefault();
        setHasFile(false);
        markOver(null);
        // A form that is open is about another file.
        if (asking || !parts.files) return;
        const { target } = event;
        const onPanel = target instanceof Element && target.closest(".side-panel");
        const found = onPanel ? opened?.card : cardUnder(target)?.dataset["card"];
        const card = found ?? null;
        const loose = event.dataTransfer.getData(LOOSE_TYPE);
        if (!loose) addFiles([...event.dataTransfer.files], card);
        else if (card) putOn(loose, card);
      }}
      className="flex h-dvh flex-col overflow-hidden"
    >
      <TopBar
        title={name}
        tab={fill(words.tab, { name })}
        {...(mark === undefined ? {} : { mark })}
        end={
          <>
            <Search
              ref={searchField}
              label={words.find}
              value={search}
              onType={find}
              onEnter={() => {
                if (search.trim()) read(reachable[0]?.id);
              }}
              onLeave={focusBoard}
            />
            <ForYou
              count={waiting}
              on={shown.forYou}
              onChange={(forYou) => {
                showOnly({ ...shown, forYou });
                if (forYou) camera.showAll();
              }}
            />
            {work ? (
              <>
                <AiTray
                  campaign={campaign}
                  work={work}
                  suggestions={suggestions.length}
                  within={() => area.current}
                  onOpen={(card) => {
                    if (card) open(card, { byKey: true });
                    else {
                      setReconcileByKey(true);
                      reconcile(true);
                    }
                  }}
                  onStop={stopJob}
                  onReview={beginReview}
                  onConnect={parts.connect ? (connected) => void connect(connected) : null}
                />
                {parts.reconcile ? (
                  <Button
                    aria-expanded={reconciling}
                    onClick={({ detail }) => {
                      setReconcileByKey(detail === 0);
                      if (work.news.length > 0 || work.reconciled)
                        reconcile(!reconciling || opened !== null);
                      else toast({ message: lines.nothing });
                    }}
                  >
                    {isReconciling ? (
                      <span className="size-2 pulsing rounded-full bg-info" />
                    ) : null}
                    {reconcileName}
                  </Button>
                ) : null}
              </>
            ) : null}
            {report}
          </>
        }
      >
        <Runs {...runChoice} />
        {newRun}
      </TopBar>
      {strip && run ? (
        <RunStrip
          key={run.id}
          campaign={campaign}
          run={run}
          opened={opened?.card ?? null}
          onOpen={open}
        />
      ) : null}
      <main className="relative flex min-h-0 flex-1">
        <div ref={area} className="relative min-w-0 flex-1" {...hover}>
          <div
            ref={place}
            data-level={level}
            data-low={low || undefined}
            data-dragging={follows || undefined}
            data-gliding={glides || undefined}
            onMouseDownCapture={(event) => {
              if (pull.pulling()) event.stopPropagation();
              else onMouseDownCapture(event);
            }}
            data-linking={linking ? true : undefined}
            onPointerDown={(event) => {
              if (!parts.change || level === "far") return;
              if (!pull.onPress(event) && !linking) onPointerDown(event);
            }}
            onDoubleClick={(event) => {
              if (!parts.change) return;
              const { target, clientX: x, clientY: y } = event;
              if (target instanceof Element && target.closest(".card, .problem-edit")) return;
              addAt(camera.pointAt({ x, y }));
            }}
            className="board on-board absolute inset-0"
          >
            {start ? (
              <EditProblem value={parts.change ? adding.editProblem : null}>
                <FadedCards value={faded}>
                  <CardTags value={tagsOf(campaign, work)}>
                    <Landing value={lands}>
                      <ReactFlow<BoardNode>
                        ref={canvas}
                        // React Flow gives it the role: arrow keys belong to the board, also when a screen
                        // reader is on. It is one Tab stop.
                        tabIndex={0}
                        aria-label={words.keys}
                        onKeyDown={onBoardKey}
                        onFocus={(event) => {
                          // With the mouse, nobody asked for a card yet.
                          const byKey = event.currentTarget.matches(":focus-visible");
                          if (byKey && !here) moveTo(reachable[0]?.id);
                        }}
                        nodes={nodes}
                        edges={NO_EDGES}
                        nodeTypes={nodeTypes}
                        defaultViewport={start}
                        minZoom={ZOOM_LEAST}
                        maxZoom={ZOOM_MOST}
                        onInit={ready}
                        // The first step of a wheel only starts a movement.
                        onMoveStart={(event, view) => {
                          show(view, event?.type === "wheel");
                        }}
                        onMove={(event, view) => {
                          show(view, event !== null);
                        }}
                        onNodeClick={onNodeClick}
                        onPaneClick={onPaneClick}
                        // Far out nearly all of them can be seen, and they stand a little beside their place.
                        onlyRenderVisibleElements={level !== "far"}
                        nodesDraggable={false}
                        nodesConnectable={false}
                        nodesFocusable={false}
                        elementsSelectable={false}
                        disableKeyboardA11y
                        deleteKeyCode={null}
                        selectionKeyCode={null}
                        multiSelectionKeyCode={null}
                        panActivationKeyCode={null}
                        zoomActivationKeyCode={null}
                        zoomOnDoubleClick={false}
                        panOnScroll
                        panOnScrollSpeed={1}
                        proOptions={{ hideAttribution: true }}
                      >
                        <ViewportPortal>
                          {held && follows ? <Lands held={held} placed={placed} /> : null}
                          <svg ref={under} aria-hidden="true" className="wires wires-under" />
                          <svg ref={above} aria-hidden="true" className="wires wires-over" />
                        </ViewportPortal>
                      </ReactFlow>
                    </Landing>
                  </CardTags>
                </FadedCards>
              </EditProblem>
            ) : null}
            <div
              ref={host}
              aria-hidden="true"
              className="hung pointer-events-none absolute inset-0"
            />
          </div>
          <svg aria-hidden="true" className="pointer-events-none fixed inset-0 size-full on-board">
            <path ref={line} className="pull" />
          </svg>
          {isEmpty ? <EmptyBoard canAdd={parts.change} /> : null}
          {live === false ? <NotLive /> : null}
          {isStillUnanswered ? (
            <StandsStill
              onAnswer={(motion) => {
                chooseMotion(motion);
                focusBoard();
              }}
            />
          ) : null}
          {linking ? (
            <LinkingBar
              line={
                isFile(campaign, linking)
                  ? fill(words.adding.loose.press, { name: adding.nameOf(linking) })
                  : fill(words.connect.press, { card: adding.nameOf(linking) })
              }
              onCancel={() => {
                link(null);
                focusBoard();
              }}
            />
          ) : null}
          {choice ? (
            <WhichWay
              {...choice}
              onPick={make}
              onClose={() => {
                setChoice(null);
                focusBoard();
              }}
            />
          ) : null}
          <CornerTools
            percent={percent}
            map={
              level === "far" ? null : (
                <BoardMap
                  cards={placed.cards}
                  all={all}
                  faded={faded}
                  seen={seen}
                  onGoTo={(point) => {
                    camera.lookAt(point);
                    focusBoard();
                  }}
                />
              )
            }
            onTidy={parts.change && byHand.length > 0 ? tidyUp : null}
            onNewCard={
              parts.change
                ? () => {
                    addAt(camera.middle());
                  }
                : null
            }
            loose={
              parts.files ? (
                <LooseFiles
                  files={looseFiles(campaign)}
                  within={() => area.current}
                  onPick={(file) => {
                    link(file);
                    requestAnimationFrame(focusBoard);
                  }}
                  onOpen={putOn}
                  onFiles={(files) => {
                    addFiles(files, null);
                  }}
                />
              ) : null
            }
            steps={
              parts.change
                ? {
                    canUndo: campaign.canUndo,
                    canRedo: campaign.canRedo,
                    onUndo: undo,
                    onRedo: redo,
                  }
                : null
            }
            keys={<KeysDialog open={keysOpen} onOpen={setKeysOpen} />}
            onZoom={zoom}
            onFit={camera.showAll}
            onClicked={focusBoard}
          />
          {reviewed && review && toReview ? (
            <ReviewBar
              campaign={campaign}
              asked={reviewed}
              at={review.all.length - toReview.length + 1}
              all={review.all.length}
              showButton={showButton}
              onDecide={(accepted) => void decideOn(reviewed, accepted)}
              onLater={() => {
                later(reviewed);
              }}
              onOpen={() => {
                if (reviewed.card) open(reviewed.card, { byKey: true });
              }}
              onStop={() => {
                stopReview();
                focusBoard();
              }}
            />
          ) : null}
          {level === "far" ? (
            <div className="pointer-events-none absolute inset-x-0 bottom-0 z-(--layer-tools) @container">
              <div className="pointer-events-auto absolute right-3 bottom-15 rounded-l border border-border-control bg-surface-panel px-3 py-2 shadow-float @tools:bottom-3">
                <Legend label={words.legend} entries={LEGEND} rest={words.dashed} />
              </div>
            </div>
          ) : null}
        </div>
        {opened && openedDetail ? (
          <CardPanel
            key={opened.card}
            campaign={campaign}
            detail={openedDetail}
            opened={opened}
            ai={ai}
            onOpen={(card) => {
              open(card, { byKey: true });
            }}
            onConnect={() => {
              startLink(opened.card);
              focusBoard();
            }}
            onFiles={(files) => {
              addFiles(files, opened.card);
            }}
            onCurve={(curve, from) => {
              adding.addCurve(curve, from, opened.card);
            }}
            edit={{
              onRight: adding.checked,
              onChange: (file) => {
                adding.changeFile(file, opened.card);
              },
            }}
            onEditProblem={adding.editProblem}
            onDecide={(proposal, accepted) => {
              const one = [...suggestions, ...decisions.waiting].find(({ id }) => id === proposal);
              if (one) void decideOn(one, accepted);
            }}
            onClose={closePanel}
          />
        ) : reconciling && work ? (
          <ReconcilePanel
            campaign={campaign}
            work={work}
            chosen={decision?.id ?? null}
            byKey={reconcileByKey}
            onChoose={(one) => {
              // One that was decided on only shows its card.
              if (decisions.waiting.some(({ id }) => id === one.id)) {
                setChosen(one.id);
                setDecided([]);
              }
              flyTo(one);
            }}
            onDecide={(one, accepted) => void decideOn(one, accepted)}
            onRest={decideOnRest}
            onStart={() => void ask({ kind: "reconcile", prompt: "", card: null }, null)}
            onStop={stopJob}
            onTakeBack={
              parts.takeBackReconcile
                ? () => {
                    void takeBackReconcile(lines.takenBack).then((taken) => {
                      if (taken) camera.showAll();
                    });
                  }
                : null
            }
            onOpen={(card) => {
              open(card, { byKey: true });
            }}
            onGoTo={(card) => {
              const box = cardWith(card ?? undefined)?.box;
              goTo(card);
              if (box) camera.read(box);
              else camera.showAll();
            }}
            onClose={() => {
              reconcile(false);
              focusBoard();
            }}
          />
        ) : null}
      </main>
      {dialog}
      {explaining ? (
        <WhyNot
          proposal={explaining}
          onSave={(op, message) => {
            setExplaining(null);
            void change([op], message);
          }}
          onClose={() => {
            setExplaining(null);
          }}
          onClosed={() => {
            // The message that led here is gone.
            focusBoard();
            return true;
          }}
        />
      ) : null}
      {fan && fanned ? (
        <Fan
          key={fan.card}
          detail={fanned}
          elements={elements}
          bounds={() => frame.current?.getBoundingClientRect()}
          byKey={fan.byKey}
          onPick={(picked, byKey) => {
            open(fanned.id, { byKey, ...picked });
            if (!byKey && !picked.at) focusBoard();
          }}
          onClosed={() => {
            const { activeElement } = document;
            // Someone may be typing in the panel meanwhile.
            const lost = activeElement === document.body || activeElement?.closest(".fan");
            spread(null);
            if ((fan.byKey && !opened) || lost) focusBoard();
          }}
        />
      ) : null}
    </div>
  );
}
