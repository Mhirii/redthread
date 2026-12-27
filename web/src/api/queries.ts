import { queryOptions } from "@tanstack/react-query";

import { api } from "./index";

export const sessionsQuery = queryOptions({ queryKey: ["sessions"], queryFn: api.sessions });
