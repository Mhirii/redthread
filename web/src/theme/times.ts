/* Times that scripts need, in milliseconds. Those of the style sheets are in theme.css. */

/** How long a toast stays: with nothing to press, with one action, and with two. */
export const TOAST_STAYS = [2_000, 5_000, 8_000] as const;

/** How long the pointer rests on something before its tooltip shows. */
export const TOOLTIP_WAITS = 400;

/** How long the server gets to answer before a page says that it can't be reached. */
export const ANSWER_WAITS = 30_000;

/** How long something big loads before the loading screen shows. */
export const LOADING_WAITS = 300;

/** How long until the loading screen admits that it takes long. */
export const LOADING_IS_SLOW = 5_000;
