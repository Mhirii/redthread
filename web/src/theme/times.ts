/* Times that scripts need, in milliseconds. Those of the style sheets are in theme.css. */

/** How long a toast stays: with nothing to press, with one action, and with two. */
export const TOAST_STAYS = [2_000, 5_000, 8_000] as const;

/** How long the pointer rests on something before its tooltip shows. */
export const TOOLTIP_WAITS = 400;
