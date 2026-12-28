import { useMutation } from "@tanstack/react-query";
import { type ReactNode, useRef, useState } from "react";

import { fill, text } from "../text/en";
import { Button } from "./Button";
import { ListRow } from "./List";
import { NameForm } from "./NameForm";
import { toast } from "./toast";

type Props = {
  name: string;
  /** The name as a link, for those who may open it. */
  title: ReactNode;
  detail?: ReactNode;
  /** Ends once the new name is on the page. Missing for those who may not rename it. */
  rename?: ((name: string) => Promise<unknown>) | undefined;
};

/** A project or a campaign in its list. Its name is changed in place. */
export function NamedRow({ name, title, detail, rename }: Props) {
  const [open, setOpen] = useState(false);
  const button = useRef<HTMLSpanElement>(null);
  const words = text.names;
  const close = () => {
    setOpen(false);
    button.current?.querySelector("button")?.focus();
  };
  const change = useMutation({
    mutationFn: async (next: string) => rename?.(next),
    onSuccess: () => {
      toast({ message: words.renamed });
      close();
    },
  });
  return (
    <ListRow
      title={title}
      detail={detail}
      end={
        rename ? (
          <span ref={button}>
            <Button
              size="s"
              aria-expanded={open}
              aria-label={fill(words.renameWhat, { name })}
              onClick={() => {
                change.reset();
                setOpen(!open);
              }}
            >
              {words.rename}
            </Button>
          </span>
        ) : null
      }
      below={
        open ? (
          <NameForm
            label={words.newName}
            submit={words.save}
            now={name}
            working={change.isPending}
            error={change.error}
            onName={(next) => {
              change.mutate(next);
            }}
            onCancel={close}
          />
        ) : null
      }
    />
  );
}
