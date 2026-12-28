import "@xyflow/react/dist/base.css";
import "../theme/board.css";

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
import { useBoardState } from "../state/board";
import { fill, text } from "../text/en";
import { ZOOM_LEAST, ZOOM_MOST, ZOOM_STEP } from "../theme/sizes";
import { Choice } from "../ui/Choice";
import { Legend } from "../ui/Legend";
import { Search } from "../ui/Search";
import { TopBar } from "../ui/TopBar";
import { BoardMap } from "./BoardMap";
import { around } from "./camera";
import { CornerTools } from "./CornerTools";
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
  const { current, picked, search, goTo, pick, find } = useBoardState();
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
  // The keys still reach what only fades beside the picked card.
  const beside = picked && current ? connectedTo(current, links) : null;
  const faded = beside
    ? new Set([...left, ...placed.cards.flatMap(({ id }) => (beside.has(id) ? [] : [id]))])
    : left;
  const here = placed.cards.find(({ id }) => id === current);
  /** What someone asks for next takes the place of the picked card. */
  const showOnly = (next: Shown) => {
    pick(null);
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
  const read = (id: string | undefined, byHand = false) => {
    const card = cardWith(id);
    if (!card) return;
    if (byHand) pick(card.id);
    else goTo(card.id);
    camera.read(card.box);
    focusBoard();
  };
  const zoom = (closer: boolean) => {
    camera.zoom(closer ? ZOOM_STEP : 1 / ZOOM_STEP, here?.box);
  };

  /** The keys that work while the board has the focus. */
  const onBoardKey = (event: KeyboardEvent) => {
    if (event.ctrlKey || event.metaKey || event.altKey) return;
    // One thing at a time.
    if (event.key === "Escape") {
      if (search) find("");
      else pick(null);
    }
    if (event.key === "Enter" && here) pick(here.id);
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
    if (event.ctrlKey || event.metaKey || event.altKey || keysOpen || typing(event.target)) return;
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
  const onNodeClick = (event: MouseEvent, node: BoardNode) => {
    if (event.detail > 1) camera.goOn();
    else if (node.type === "problem") {
      goTo(null);
      if (level !== "near") camera.showBox(node.data.box);
    } else if (level === "near") pick(node.id);
    else read(node.id, true);
  };

  const onPaneClick = () => {
    goTo(null);
  };

  const { name } = campaign.project;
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
        <Choice
          label={words.runs}
          options={[
            { value: ALL_RUNS, name: words.allRuns },
            ...campaign.runs.map((one) => ({ value: String(one.number), name: runName(one) })),
          ]}
          chosen={run ? String(run.number) : ALL_RUNS}
          onChoose={(value) => {
            showOnly({ ...shown, run: value === ALL_RUNS ? null : Number(value) });
          }}
        />
      </TopBar>
      <main className="relative min-h-0 flex-1">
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
      </main>
    </div>
  );
}
