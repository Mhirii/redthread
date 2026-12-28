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

export const PROBLEM_COLUMNS = 3;

/** How far a short column of cards starts below a tall one, at most. */
export const COLUMN_DROP = 80;
