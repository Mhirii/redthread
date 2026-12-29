/* Sizes that the board needs in scripts, in pixels at 100%. Those of the style sheets are in
   theme.css. */

export const CARD_WIDTH = 280;

/** Between cards: beside each other, and one above the other. */
export const CARD_GAP = { x: 76, y: 30 } as const;

/** The least that stays free beside a card that a person placed between two columns. */
export const CARD_GAP_LEAST = 24;

/** Between a problem's edge and its cards. */
export const PROBLEM_PADDING = 36;

/** Kept for a problem's name, which grows when zooming out. */
export const PROBLEM_HEAD = 178;

export const PROBLEM_LEAST_HEIGHT = 260;

/** Between problems, on every side. */
export const PROBLEM_GAP = 80;

/** The shape that the board fills, the same for everyone. */
export const BOARD_SHAPE = { width: 16, height: 9 } as const;

/** How far a short column of cards starts below a tall one, at most. */
export const COLUMN_DROP = 80;

/** What the files under a card add to its height. */
export const STACK_HEIGHT = 43;

/** From here down, cards show a larger title and nothing else, and then only a colour. */
export const ZOOM_LEVELS = { mid: 0.62, far: 0.34 } as const;

export const ZOOM_LEAST = 0.05;
export const ZOOM_MOST = 1.6;
/** How much one press zooms. */
export const ZOOM_STEP = 1.3;
/** What a card is read at when someone goes to it. */
export const ZOOM_TO_READ = 0.88;
/** To see the cards it is tied to as well, and still read them all. */
export const ZOOM_TO_READ_LEAST = 0.63;

/** A long list on the opened card starts with this many. */
export const ROWS_FIRST = 3;
/** And its text with this many, as `.panel-text` says too. */
export const LINES_FIRST = 3;

/** How large a problem's name is drawn at the middle level, and on the screen further out. */
export const LABEL_MID = 1.5;
export const LABEL_FAR = 0.6;
/** From where a name grows no further, and takes the place of the line below it. */
export const LABEL_MOST = 5;
/** The same for a problem that is one card wide, where a larger one would break every word. */
export const LABEL_NARROW = 2;

/** Kept free around the board when all of it is shown, and below it for the tools. */
export const FIT_PADDING = 18;
export const FIT_BOTTOM = 80;
/** The same with the map above them, which is there unless the board is far away. */
export const FIT_BOTTOM_MAP = 172;

/** A wheel that turns this far at once is a mouse's, which zooms. A trackpad's moves the board. */
export const WHEEL_NOTCH = 40;
export const WHEEL_ZOOM = 0.0016;

/** The larger title of the middle level. */
export const SHORT_TITLE = { line: 32, icon: 28, value: 50, padding: 24, most: 3 } as const;

/** The small line over all runs on a symptom. */
export const RUNS_LINE = { width: 250, height: 44 } as const;

/** Where a red thread is pinned, from a card's edges, and how large the pin is. */
export const PIN = {
  inset: 7,
  top: 8,
  radius: 7,
  shadow: 3,
  shine: 2,
  shineAt: -2.2,
  shineOpacity: 0.7,
} as const;
export const THREAD_WIDTH = 3.6;
/** Its shadow is this far below it. */
export const THREAD_SHADOW = { width: 4, below: 5, opacity: 0.28 } as const;
/** How far a thread hangs below its lower pin, at most. */
export const THREAD_SAG = 34;
/** How far a link between two cards of one column goes around them. */
export const LINK_BULGE = 50;
/** Cards that stand this close to one above the other are in one column. */
export const SAME_COLUMN = 40;

/** The space that the drawing of a file is made in. */
export const DRAWING = { width: 288, height: 152 } as const;

/** The measurements of one card over the same time, one below the other. */
export const CLOCK = { left: 44, right: 8, top: 20, lane: 66, gap: 8, most: 3 } as const;

/** Files of a stack, dealt out on a circle: at most `most` degrees in all. */
export const FAN = {
  width: 268,
  height: 196,
  /** A failed action has no drawing. It grows with its name, by about a line for so many letters. */
  short: 104,
  letters: 26,
  line: 24,
  radius: 760,
  step: 15,
  most: 44,
  below: 18,
  edge: 14,
  /** How far the others make room for the one that is lifted. */
  aside: 34,
  /** All on its right move so far, or a strip beside it would be too small to click. */
  clear: 24,
} as const;

/** Over every other card. */
export const LIFTED = 1000;

/** While something is dragged. */
export const DRAG = {
  /** How far the mouse goes before a press is a drag. */
  starts: 4,
  /** How near an edge pulls, on the board. */
  snap: 12,
  /** How far one press of Alt with an arrow moves a card. */
  step: 20,
} as const;

/** A row of the script tree, until it is measured. On a touch screen it is higher. */
export const TREE_ROW = 36;
/** How many rows are kept ready above and below those that show. */
export const TREE_SPARE = 8;
