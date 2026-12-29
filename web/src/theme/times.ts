/* Times that scripts need, in milliseconds. Those of the style sheets are in theme.css. */

/** How long a toast stays: with nothing to press, with one action, and with two. */
export const TOAST_STAYS = [2_000, 5_000, 8_000] as const;

/** How long the pointer rests on something before its tooltip shows. */
export const TOOLTIP_WAITS = 400;

/** How long the server gets to answer before a page says that it can't be reached. */
export const ANSWER_WAITS = 30_000;

/** The same for what evidence shows. A query has 30 s, and then the server says so itself. */
export const READING_WAITS = 45_000;

/** How long someone rests from typing before the search starts. */
export const SEARCH_WAITS = 300;

/** How long something big loads before the loading screen shows. */
export const LOADING_WAITS = 300;

/** How long until the loading screen admits that it takes long. */
export const LOADING_IS_SLOW = 5_000;

/** How long the board takes to get somewhere. The same as `speed-slow`. */
export const BOARD_MOVES = 420;

/** How long something counts as new on the board. A little longer than it takes to land. */
export const BOARD_LANDS = 600;

/** How long one part of a big file gets to arrive, which on a slow line takes minutes. */
export const PART_WAITS = 600_000;

/** A wheel that rested this long starts a new movement. */
export const WHEEL_PAUSE = 200;

/** How long a red thread takes to draw itself. The same as `speed-thread`. */
export const THREAD_DRAWS = 1_300;

/** Frames that take this long, so many in a row, mean that the computer can't keep up. After a
 *  pause it counts from the start. */
export const SLOW_FRAMES = { each: 40, count: 40, pause: 1_000 } as const;

/** How long the pointer rests on a stack before it fans out, and is away before it folds again. */
export const FAN_WAITS = { open: 200, close: 240 } as const;

/** How long until a part of a file is sent again after it failed, each time a little longer. */
export const RETRY_WAITS = [1_000, 5_000, 15_000] as const;

/** How long a board that lost its connection rests between two tries. */
export const LIVE_TRIES = 3_000;

/** How often a page asks how far the reading of its files is. */
export const PROGRESS_ASKS = 2_000;

/** How often a page asks whether a finished analysis is still the last one. */
export const RESULT_ASKS = 10_000;

/** How often a board asks whether an AI is still connected. The rest comes by itself. */
export const CONNECTED_ASKS = 60_000;

/** How long a board relies on what the script of a run calls everything. */
export const ELEMENTS_LAST = 300_000;

/** How often the demo asks how far its AI is, and how often the seconds go on. */
export const WORK_LOOKS = 1_000;
