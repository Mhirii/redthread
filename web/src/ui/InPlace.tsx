import { type KeyboardEvent, useEffect, useRef, useState } from "react";

type Props = {
  label: string;
  value: string;
  onSave: (value: string) => void;
  /** Left with a key, so the focus needs a new place. */
  onDone?: () => void;
  /** A title is one line, and can't be empty. */
  lines?: boolean;
  placeholder?: string;
};

/** Text that is edited where it stands. It saves when someone leaves it, and Esc takes it back. */
export function InPlace({ label, value, onSave, onDone, lines = false, placeholder }: Props) {
  const [typed, setTyped] = useState<string | null>(null);
  const [known, setKnown] = useState(value);
  const field = useRef<HTMLTextAreaElement>(null);
  if (known !== value) {
    setKnown(value);
    // Saved. Anything else is still being written, so a new value from someone else waits.
    if (typed === value) setTyped(null);
  }
  const shown = typed ?? value;
  useEffect(() => {
    // Not every browser can do this in a style sheet yet.
    const element = field.current;
    if (!element) return;
    element.style.height = "0";
    element.style.height = `${element.scrollHeight}px`;
    // oxlint-disable-next-line react/exhaustive-effect-dependencies -- the text is what makes it taller
  }, [shown]);
  const onKeyDown = (event: KeyboardEvent<HTMLTextAreaElement>) => {
    if (event.key === "Escape" && typed !== null && typed !== value) {
      // Only the text, not the panel around it.
      event.preventDefault();
      setTyped(null);
    }
    const done = event.key === "Enter" && !event.nativeEvent.isComposing;
    if (done && (!lines || event.ctrlKey || event.metaKey)) {
      event.preventDefault();
      event.currentTarget.blur();
      onDone?.();
    }
  };
  return (
    <textarea
      ref={field}
      rows={1}
      aria-label={label}
      value={shown}
      placeholder={placeholder}
      onChange={(event) => {
        setTyped(lines ? event.target.value : event.target.value.replaceAll("\n", " "));
      }}
      onKeyDown={onKeyDown}
      onBlur={() => {
        const next = (typed ?? value).trim();
        const same = next === value || (!lines && next === "");
        // What is saved stays, or the field would shrink for a moment and move what is below it.
        setTyped(same ? null : next);
        if (!same) onSave(next);
      }}
      className="-mx-1.5 block w-full resize-none overflow-hidden rounded-s bg-transparent px-1.5 wrap-anywhere placeholder:text-ink-muted hover:tint-hover focus-visible:outline-offset-0"
    />
  );
}
