import { Fragment, type ReactNode } from "react";

/** A line whose words in {braces} are more than words, such as links. */
export function Sentence({ line, parts }: { line: string; parts: Record<string, ReactNode> }) {
  const pieces = line.split(/\{(\w+)\}/u);
  // Every second one is a name.
  return pieces.map((piece, at) => (
    // oxlint-disable-next-line react/no-array-index-key -- the pieces of a line never move
    <Fragment key={at}>{at % 2 === 1 ? parts[piece] : piece}</Fragment>
  ));
}
