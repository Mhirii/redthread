import { createClient } from "./client";
import { createApi } from "./endpoints";

let toLogin: (() => void) | null = null;

/** Says where to go when the login is over. */
export function whenLoggedOut(go: () => void) {
  toLogin = go;
}

export const api = createApi(
  createClient(
    (path, init) => fetch(path, init),
    () => toLogin?.(),
  ),
);
