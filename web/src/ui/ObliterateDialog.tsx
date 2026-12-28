import { AlertDialog } from "@base-ui/react/alert-dialog";
import { useMutation, useQuery } from "@tanstack/react-query";
import { type FormEvent, useEffect, useRef, useState } from "react";

import { api } from "../api";
import type { Obliteration } from "../generated/Obliteration";
import type { ProjectContents } from "../generated/ProjectContents";
import { obliterationQuery } from "../api/queries";
import { fill, text } from "../text/en";
import { size } from "../text/size";
import { counted } from "../text/when";
import { Button } from "./Button";
import { ErrorNotice, Notice } from "./Notice";
import { Busy } from "./Progress";
import { TextField } from "./TextField";

const words = text.deletion;
const LAST_WORDS = Object.values(words.lastWords);

/** What goes with the project, as a person says it. */
export const whatGoes = ({ runs, cards, bytes }: ProjectContents) =>
  fill(words.obliterateConsequence, {
    runs: counted(words.runs, runs),
    cards: counted(words.cards, cards),
    size: size(bytes),
  });

export const whatIsLeft = (left: Obliteration["left"]) =>
  fill(words.failedDetails, {
    left: left
      ? fill(words.left, {
          files: counted(words.files, left.files),
          rows: counted(words.rows, left.rows),
        })
      : words.leftUnknown,
  });

/** One of the lines, for a number from 0 up to 1. */
export const lastWords = (name: string, chance: number) =>
  fill(LAST_WORDS[Math.floor(chance * LAST_WORDS.length)] ?? words.lastWords.neverHeard, { name });

function Outcome({ name, went }: { name: string; went: Obliteration }) {
  const [chance] = useState(Math.random);
  if (went.state === "failed") {
    return (
      <Notice tone="stopped" title={words.failed}>
        {whatIsLeft(went.left)}
      </Notice>
    );
  }
  return (
    <div aria-live="polite" className="wrap-anywhere">
      {went.state === "done" ? (
        <p>{lastWords(name, chance)}</p>
      ) : (
        <>
          <Busy>{words.busy}</Busy>
          <p className="mt-1 text-ink-muted">{words.canClose}</p>
        </>
      )}
    </div>
  );
}

type Props = {
  name: string;
  contents: ProjectContents;
  /** How far it is, once it was asked for. */
  went: Obliteration | null;
  /** The request is on its way. */
  starting: boolean;
  error: Error | null;
  /** What opened it, which gets the focus back if it is still there. */
  by: HTMLElement;
  onObliterate: (name: string) => void;
  onClose: () => void;
};

/** Asks for the name, and stays to say how it went. It is open as long as it is there. */
export function ObliterateDialog({ name, contents, went, starting, error, by, ...props }: Props) {
  const { onObliterate, onClose } = props;
  const [typed, setTyped] = useState("");
  const form = useRef<HTMLFormElement>(null);
  const close = useRef<HTMLButtonElement>(null);
  const asked = went !== null;
  useEffect(() => {
    // The field that had the focus is gone.
    if (asked) close.current?.focus();
  }, [asked]);
  const title = { running: words.working, failed: words.working, done: words.done };
  const send = (event: FormEvent) => {
    event.preventDefault();
    if (!asked && !starting && typed === name) onObliterate(typed);
  };
  return (
    <AlertDialog.Root
      open
      onOpenChange={(open) => {
        if (!open && !starting) onClose();
      }}
    >
      <AlertDialog.Portal>
        <AlertDialog.Backdrop className="fixed inset-0 z-(--layer-scrim) bg-scrim" />
        <AlertDialog.Viewport className="fixed inset-0 z-(--layer-dialog) grid place-items-center overflow-y-auto p-4">
          <AlertDialog.Popup
            initialFocus={() => form.current?.querySelector("input") ?? close.current}
            finalFocus={() =>
              by.isConnected ? by : document.querySelector<HTMLElement>("main h1")
            }
            className="w-full max-w-140 rounded-l border border-border-control bg-surface-panel px-6 py-5 text-ink shadow-float outline-none"
          >
            <AlertDialog.Title className="title text-xl wrap-anywhere">
              {fill(went ? title[went.state] : words.obliterateTitle, { name })}
            </AlertDialog.Title>
            <form ref={form} noValidate onSubmit={send} className="mt-2 flex flex-col gap-4">
              {went ? (
                <Outcome name={name} went={went} />
              ) : (
                <>
                  <AlertDialog.Description>{whatGoes(contents)}</AlertDialog.Description>
                  <TextField
                    label={words.typeName}
                    value={typed}
                    onChange={(event) => {
                      setTyped(event.currentTarget.value);
                    }}
                    autoComplete="off"
                    spellCheck={false}
                  />
                </>
              )}
              <ErrorNotice error={error} />
              <div className="mt-1 flex justify-end gap-2">
                <AlertDialog.Close ref={close} disabled={starting} render={<Button />}>
                  {asked ? words.close : words.obliterateKeep}
                </AlertDialog.Close>
                {asked ? null : (
                  <Button type="submit" look="danger" disabled={typed !== name} working={starting}>
                    {words.obliterateConfirm}
                  </Button>
                )}
              </div>
            </form>
          </AlertDialog.Popup>
        </AlertDialog.Viewport>
      </AlertDialog.Portal>
    </AlertDialog.Root>
  );
}

/** What the dialog is about, once the numbers are there. */
export type ToObliterate = {
  project: { id: string; name: string };
  contents: ProjectContents;
  by: HTMLElement;
};

/** The dialog with the requests behind it. */
export function Obliterating({
  what: { project, contents, by },
  onAsked,
  onClose,
}: {
  what: ToObliterate;
  /** From now on it is hidden, whatever happens. */
  onAsked: () => void;
  onClose: (asked: boolean) => void;
}) {
  const start = useMutation({
    mutationFn: async (name: string) => api.obliterate(project.id, name),
    onSuccess: onAsked,
  });
  const asked = start.isSuccess;
  const { data, error } = useQuery({ ...obliterationQuery(project.id), enabled: asked });
  const went = asked ? (data ?? { state: "running" as const, left: null }) : null;
  return (
    <ObliterateDialog
      name={project.name}
      contents={contents}
      went={went}
      starting={start.isPending}
      // Once it has ended, nothing more is asked that matters.
      error={asked && went?.state !== "running" ? null : (start.error ?? error)}
      by={by}
      onObliterate={(name) => {
        start.mutate(name);
      }}
      onClose={() => {
        onClose(asked);
      }}
    />
  );
}
