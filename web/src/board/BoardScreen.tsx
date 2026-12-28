import "@xyflow/react/dist/base.css";
import "../theme/board.css";
import "../theme/panel.css";

import { ReactFlow, ViewportPortal } from "@xyflow/react";
import {
  type KeyboardEvent,
  type MouseEvent,
  useEffect,
  useEffectEvent,
  useRef,
  useState,
} from "react";

import type { CampaignBoard } from "../api/board";
import { type Opened, useBoardState } from "../state/board";
import { fill, text } from "../text/en";
import { ZOOM_LEAST, ZOOM_MOST, ZOOM_STEP } from "../theme/sizes";
import { Choice } from "../ui/Choice";
import { Legend } from "../ui/Legend";
import { Search } from "../ui/Search";
import { Select } from "../ui/Select";
import { TopBar } from "../ui/TopBar";
import { BoardMap } from "./BoardMap";
import { useActions } from "./backend";
import { around } from "./camera";
import { CardPanel } from "./CardPanel";
import { CornerTools } from "./CornerTools";
import { detailOf } from "./detail";
import { Fan, useStackHover } from "./Fan";
import { ForYou } from "./ForYou";
import { KeysDialog } from "./KeysDialog";
import { type Placed, sceneOf } from "./layout";
import { fadedBy, type ProblemLook, runName } from "./look";
import { type Direction, nearest, nextProblem } from "./move";
import { type BoardNode, FadedCards, nodesOf, nodeTypes } from "./nodes";
import { connectedTo, linksOf } from "./threads";
import { useCamera } from "./useCamera";
import { useMouseWheel } from "./useWheel";
import { useWires } from "./useWires";

const words = text.board;

const ARROWS: Record<string, Direction> = {
  ArrowLeft: "left",
  ArrowRight: "right",
  ArrowUp: "up",
  ArrowDown: "down",
};
const NO_EDGES: never[] = [];
const ALL_RUNS = "all";
const MOST_IN_A_ROW = 7;
const LEGEND = (["symptom", "hypothesis", "root_cause", "recommendation", "change"] as const).map(
  (colour) => ({ colour, name: words.kinds[colour] }),
);

/** Also what the address holds, so that a link shows the same. */
export type Shown = { run: number | null; forYou: boolean };

type Props = {
  campaign: CampaignBoard;
  problems: ProblemLook[];
  placed: Placed;
  /** A word beside the project's name. */
  mark?: string;
  shown: Shown;
  onShow: (shown: Shown) => void;
};

const typing = (target: EventTarget | null) =>
  target instanceof Element && target.matches("input, textarea, select, [contenteditable]");

export function BoardScreen({ campaign, problems, placed, mark, shown, onShow }: Props) {
  const { current, opened, fan, search, goTo, open, close, spread, find } = useBoardState();
  const { undo, redo } = useActions();
  const [keysOpen, setKeysOpen] = useState(false);
  const searchField = useRef<HTMLInputElement>(null);
  const all = around(placed.problems.map(({ box }) => box));
  const links = linksOf(campaign);
  const { wires, host, low } = useWires(sceneOf(placed, links, current));
  // Taken apart as well, or the compiler takes all of `wires` for a ref.
  const { under, over } = wires;
  const camera = useCamera(all, (view) => {
    wires.look(view);
  });
  // Taken apart, or the React Compiler skips this component and every key draws every card again.
  const { frame, canvas, percent, seen, place, ready, start, level, show } = camera;
  useMouseWheel(frame, camera.zoomAt);

  const run = campaign.runs.find(({ number }) => number === shown.run);
  const left = fadedBy(problems, { run: run?.id ?? null, forYou: shown.forYou, search });
  const reachable = placed.cards.filter(({ id }) => !left.has(id));
  const openedDetail = opened ? detailOf(campaign, opened.card) : null;
  const fanned = fan ? detailOf(campaign, fan.card) : null;
  // The keys still reach what only fades beside the opened card.
  const beside = openedDetail ? connectedTo(openedDetail.id, links) : null;
  const faded = beside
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
  const hover = useStackHover((id) => {
    if (!fan) spreadOut(id, false);
  });
  // The panel takes its room first, and then the card is moved to where it can be seen.
  const reveal = useEffectEvent((card: Opened["card"]) => {
    const box = cardWith(card)?.box;
    if (box) camera.reveal(box);
  });
  const openedCard = opened?.card;
  useEffect(() => {
    if (openedCard) reveal(openedCard);
  }, [openedCard]);
  const zoom = (closer: boolean) => {
    camera.zoom(closer ? ZOOM_STEP : 1 / ZOOM_STEP, here?.box);
  };

  /** The keys that work while the board has the focus. */
  const onBoardKey = (event: KeyboardEvent) => {
    if (event.ctrlKey || event.metaKey || event.altKey) return;
    // One thing at a time.
    if (event.key === "Escape") {
      if (search) find("");
      else close();
    }
    if (event.key === "Enter" && here) {
      // Or it would also press the button that takes the focus.
      event.preventDefault();
      open(here.id, { byKey: true });
    }
    if (event.key.toLowerCase() === "f" && here) {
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
    if (event.altKey || keysOpen || fan || typing(event.target)) return;
    if (event.ctrlKey || event.metaKey) {
      // A dialog that asks something comes first.
      const asked = document.querySelector('[role="alertdialog"]');
      if (event.key.toLowerCase() !== "z" || asked) return;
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
    // Nothing has the focus, so nothing else hears it.
    if (document.activeElement === document.body) actions["Escape"] = closePanel;
    const action = actions[event.key];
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
  const nodes = nodesOf(placed);
  const onPaneClick = () => {
    goTo(null);
    close();
  };

  const onNodeClick = (event: MouseEvent, node: BoardNode) => {
    if (event.detail > 1) camera.goOn();
    else if (node.type === "problem") {
      onPaneClick();
      if (level !== "near") camera.showBox(node.data.box);
    } else if (event.target instanceof Element && event.target.closest(".stack")) {
      spreadOut(node.id, false);
    } else open(node.id, { byKey: false });
  };

  const { name } = campaign.project;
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
    <div className="flex h-dvh flex-col overflow-hidden">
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
          </>
        }
      >
        <Runs {...runChoice} />
      </TopBar>
      <main className="relative flex min-h-0 flex-1">
        <div className="relative min-w-0 flex-1" {...hover}>
          <div
            ref={place}
            data-level={level}
            data-low={low || undefined}
            className="board on-board absolute inset-0"
          >
            {start ? (
              <FadedCards value={faded}>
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
                    <svg ref={under} aria-hidden="true" className="wires wires-under" />
                    <svg ref={over} aria-hidden="true" className="wires wires-over" />
                  </ViewportPortal>
                </ReactFlow>
              </FadedCards>
            ) : null}
            <div ref={host} aria-hidden="true" className="pointer-events-none absolute inset-0" />
          </div>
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
            canUndo={campaign.canUndo}
            canRedo={campaign.canRedo}
            onUndo={undo}
            onRedo={redo}
            keys={<KeysDialog open={keysOpen} onOpen={setKeysOpen} />}
            onZoom={zoom}
            onFit={camera.showAll}
            onClicked={focusBoard}
          />
          {level === "far" ? (
            <div className="absolute right-3 bottom-3 z-(--layer-tools) rounded-l border border-border-control bg-surface-panel px-3 py-2 shadow-float">
              <Legend label={words.legend} entries={LEGEND} rest={words.dashed} />
            </div>
          ) : null}
        </div>
        {opened && openedDetail ? (
          <CardPanel
            key={opened.card}
            campaign={campaign}
            detail={openedDetail}
            opened={opened}
            onOpen={(card) => {
              open(card, { byKey: true });
            }}
            onClose={closePanel}
          />
        ) : null}
      </main>
      {fan && fanned ? (
        <Fan
          key={fan.card}
          detail={fanned}
          bounds={() => frame.current?.getBoundingClientRect()}
          byKey={fan.byKey}
          onPick={(file, byKey) => {
            open(fanned.id, { byKey, ...(file ? { file } : {}) });
            if (!byKey) focusBoard();
          }}
          onClosed={() => {
            const { activeElement } = document;
            // Someone may be typing in the panel meanwhile.
            const lost = activeElement === document.body || activeElement?.closest(".fan");
            spread(null);
            if (fan.byKey || lost) focusBoard();
          }}
        />
      ) : null}
    </div>
  );
}
