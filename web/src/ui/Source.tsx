import { Button } from "@base-ui/react/button";

type Props = {
  /** Points at a file on the same card. */
  number: string;
  /** What a screen reader says, starting with the number. */
  name: string;
  onOpen: () => void;
};

/** What a sentence rests on. */
export function Source({ number, name, onOpen }: Props) {
  return (
    <Button
      aria-label={name}
      onClick={onOpen}
      className="mx-px cursor-pointer rounded-s border border-border-control px-1.5 text-sm font-medium text-info hover:tint-hover"
    >
      {number}
    </Button>
  );
}
