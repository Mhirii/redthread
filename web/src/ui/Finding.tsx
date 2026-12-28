import { type ReactNode, useId, useState } from "react";

import { fill, text } from "../text/en";
import { Button } from "./Button";
import { ListRow } from "./List";

const words = text.parsed;

/** One kind of thing to look at. What it holds folds out. */
export function Finding({
  title,
  why,
  children,
}: {
  title: string;
  why: string;
  children?: ReactNode;
}) {
  const id = useId();
  const [isOpen, setOpen] = useState(false);
  return (
    <ListRow
      title={title}
      detail={why}
      end={
        children ? (
          <Button
            size="s"
            aria-expanded={isOpen}
            aria-controls={isOpen ? id : undefined}
            aria-label={fill(isOpen ? words.hideThis : words.showThis, { title })}
            onClick={() => {
              setOpen(!isOpen);
            }}
          >
            {isOpen ? words.hide : words.show}
          </Button>
        ) : null
      }
      below={
        isOpen ? (
          <div id={id} className="pl-4">
            {children}
          </div>
        ) : null
      }
    />
  );
}
