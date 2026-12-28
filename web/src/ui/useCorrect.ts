import { useMutation, useQueryClient } from "@tanstack/react-query";

import { runQuery, scriptQuery } from "../api/queries";
import { useScript } from "./ScriptContext";

/** Sends what a person says about the script. The server then puts everything together again. */
export function useCorrect() {
  const queries = useQueryClient();
  const { run, isChanging } = useScript();
  const correct = useMutation({
    mutationFn: async (send: () => Promise<unknown>) => {
      await send();
      await queries.invalidateQueries(runQuery(run));
      // For when it was quicker than the question before. Otherwise it is asked for again later.
      await queries.invalidateQueries(scriptQuery(run));
    },
  });
  // Until the answer shows what was said, the button that said it goes on working.
  return { ...correct, isWorking: correct.isPending || (correct.isSuccess && isChanging) };
}
