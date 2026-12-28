import { Button } from "@base-ui/react/button";

import { Icon, type IconName } from "./Icon";

type Props = {
  /** What a screen reader says, starting with the number. */
  name: string;
  onOpen: () => void;
} & (
  | {
      /** Points at a file on the same card. */
      number: string;
    }
  | {
      /** Points at a card of this kind. */
      kind: IconName;
    }
);

/** What a sentence rests on. */
export function Source({ name, onOpen, ...what }: Props) {
  const isCard = "kind" in what;
  return (
    <Button
      aria-label={name}
      title={isCard ? name : undefined}
      onClick={onOpen}
      data-kind-colour={isCard ? what.kind : undefined}
      className={`cursor-pointer rounded-s border border-border-control hover:tint-hover ${
        isCard
          ? "ml-1 inline-grid size-6 kind-ink place-items-center align-middle"
          : "mx-px px-1.5 text-sm font-medium text-info"
      }`}
    >
      {isCard ? <Icon name={what.kind} size={13} /> : what.number}
    </Button>
  );
}
