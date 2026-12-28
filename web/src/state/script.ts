import { create } from "zustand";

import type { ElementId } from "../generated/script/ElementId";

/** The step someone looks at, by run. Not in the address: it changes with every arrow key, and Safari
 *  only lets a page change its address a hundred times in half a minute. */
export const useLooked = create<Record<string, ElementId>>()(() => ({}));
