import { Icon } from "./Icon";

export type TagTone = "plain" | "good" | "look" | "news";
type Props = {
  tone: TagTone;
  /** The AI is on it right now. */
  reading?: boolean | undefined;
  children: string;
};

/** A label on the edge of a card, while something about it is under review. */
export const Tag = ({ tone, reading, children }: Props) => (
  <span className="card-tag" data-tone={tone}>
    {reading ? <Icon name="robot" size={13} /> : null}
    <span>{children}</span>
  </span>
);
