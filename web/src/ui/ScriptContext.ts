import { createContext, useContext } from "react";

import type { ElementId } from "../generated/script/ElementId";
import type { Step, Steps } from "./steps";

type Script = {
  run: string;
  steps: Steps;
  /** Everything is being put together again, so what shows is about to change. */
  isChanging: boolean;
  /** Shows a step in the tree, with its details. */
  jump: (step: Step) => void;
};

export const ScriptContext = createContext<Script>({
  run: "",
  steps: { all: [], top: [], byId: new Map() },
  isChanging: false,
  jump: () => {},
});

export const useScript = () => useContext(ScriptContext);

export const useStep = (id: ElementId) => useScript().steps.byId.get(id);
