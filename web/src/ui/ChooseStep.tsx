import { Combobox } from "@base-ui/react/combobox";

import { fill, text } from "../text/en";
import { amount } from "../text/size";
import { Button } from "./Button";
import { useScript } from "./ScriptContext";
import { above, type Step } from "./steps";

const words = text.parsed.choose;

/** More are found by typing. */
const LISTED = 50;

/** Only these write rows, and only when they are on. */
const writesRows = ({ element }: Step) =>
  element.enabled && (element.kind === "sampler" || typeof element.kind === "object");

/** Says which step a label belongs to. */
export function ChooseStep({
  label,
  working,
  onChoose,
}: {
  label: string;
  working: boolean;
  onChoose: (step: Step) => void;
}) {
  const { steps } = useScript();
  return (
    <Combobox.Root
      items={steps.all.filter(writesRows)}
      itemToStringLabel={(step: Step) => step.element.name}
      limit={LISTED}
      value={null}
      onValueChange={(step: Step | null) => {
        if (step) onChoose(step);
      }}
    >
      <Combobox.Trigger
        render={
          <Button size="s" working={working} aria-label={fill(words.about, { label })}>
            {words.open}
          </Button>
        }
      />
      <Combobox.Portal>
        <Combobox.Positioner sideOffset={6} align="start" className="z-(--layer-menu)">
          <Combobox.Popup
            aria-label={fill(words.about, { label })}
            className="flex w-100 max-w-(--available-width) flex-col gap-2 rounded-l border border-border-control bg-surface-panel p-3 text-ink shadow-float outline-none transition-opacity duration-(--speed-fast) data-ending-style:opacity-0 data-starting-style:opacity-0"
          >
            <Combobox.Input
              aria-label={words.find}
              placeholder={words.find}
              className="h-(--control-m) rounded-m border border-border-field bg-surface-field px-3 placeholder:text-ink-muted placeholder:opacity-100"
            />
            <p className="px-3 text-sm text-ink-muted">{words.all}</p>
            <Combobox.Empty className="px-3 text-ink-muted empty:hidden">
              {words.none}
            </Combobox.Empty>
            <Combobox.List className="max-h-80 overflow-y-auto">
              {(step: Step) => (
                <Combobox.Item
                  key={step.element.id}
                  value={step}
                  className="cursor-pointer rounded-m px-3 py-2 wrap-anywhere data-highlighted:tint-hover"
                >
                  <span className="block font-medium">{step.element.name}</span>
                  <span className="block text-sm text-ink-muted">
                    {fill(words.place, {
                      number: amount(step.number),
                      path: above(step)
                        .map(({ element }) => element.name)
                        .join(" › "),
                    })}
                  </span>
                </Combobox.Item>
              )}
            </Combobox.List>
          </Combobox.Popup>
        </Combobox.Positioner>
      </Combobox.Portal>
    </Combobox.Root>
  );
}
