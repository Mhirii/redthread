import { useStore } from "zustand";

import { chooseMotion, MOTIONS, motionStore } from "../state/motion";
import { text } from "../text/en";
import { Choice } from "./Choice";

const words = text.motion;

/** Whether things move, right away and in this browser. */
export function PickMotion() {
  const chosen = useStore(motionStore, (state) => state.chosen ?? "system");
  return (
    <div>
      <p className="font-medium">{words.title}</p>
      <p className="text-sm text-ink-muted">{words.hint}</p>
      <Choice
        label={words.title}
        options={MOTIONS.map((value) => ({ value, name: words.names[value] }))}
        chosen={chosen}
        onChoose={(value) => {
          const motion = MOTIONS.find((one) => one === value);
          if (motion) chooseMotion(motion);
        }}
      />
    </div>
  );
}
