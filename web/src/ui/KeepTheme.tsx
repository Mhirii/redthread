import { useQuery } from "@tanstack/react-query";
import { useMatches } from "@tanstack/react-router";
import { useEffect } from "react";

import { meQuery } from "../api/queries";
import { showTheme } from "../state/theme";

/** Asking who it is leads to the login. So these ask nothing: anyone may open them, or they say by
 *  themselves that a page or a demo doesn't exist. */
const FOR_ANYONE = /^(?:__root__$|\/login$|\/about$|\/demo\/)/u;

/** Shows Redthread the way its person chose, once it is known who that is. */
export function KeepTheme() {
  const isKnown = useMatches({
    select: (matches) => !FOR_ANYONE.test(matches.at(-1)?.routeId ?? "__root__"),
  });
  const me = useQuery({ ...meQuery, enabled: isKnown });
  const theme = me.data?.theme;
  useEffect(() => {
    if (theme) showTheme(theme);
  }, [theme]);
  return null;
}
