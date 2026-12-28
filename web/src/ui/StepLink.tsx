import type { ElementId } from "../generated/script/ElementId";
import { text } from "../text/en";
import { useScript, useStep } from "./ScriptContext";

/** Shows a step in the tree. */
export function StepLink({ id }: { id: ElementId }) {
  const { jump } = useScript();
  const step = useStep(id);
  if (!step) return <span className="text-ink-muted">{text.parsed.goneStep}</span>;
  return (
    <button
      type="button"
      onClick={() => {
        jump(step);
      }}
      className="cursor-pointer rounded-s text-left font-medium wrap-anywhere underline decoration-border-control underline-offset-3 hover:decoration-current"
    >
      {step.element.name}
    </button>
  );
}
