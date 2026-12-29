/* Everything a person puts on the board: files, cards, and what is said about them. */
import { type ReactNode, useEffect, useEffectEvent, useState } from "react";

import type { CampaignBoard, CurveChoice } from "../api/board";
import type { EvidenceContent } from "../generated/board/EvidenceContent";
import type { Op } from "../generated/board/Op";
import { fill, text } from "../text/en";
import { toast } from "../ui/toast";
import {
  addOps,
  changeOps,
  type FileForm,
  isFile,
  moveFileOps,
  rightOps,
  runOf,
  takesFiles,
} from "./adding";
import { useActions, useBackend } from "./backend";
import type { FileLook } from "./detail";
import { CurveDialog, FileDialog, KnownFileDialog } from "./FileDialog";
import { newId } from "./ids";
import type { ProblemLook } from "./look";
import { type NewFile, readNewFile } from "./newFile";
import { NewCard } from "./NewCard";
import { ProblemDialog } from "./ProblemDialog";

const words = text.board.adding;

type Asked =
  | { type: "file"; file: NewFile; card: string | null }
  | { type: "curve"; curve: CurveChoice; run: string; card: string }
  | { type: "loose"; id: string; card: string | null }
  | { type: "change"; file: FileLook; card: string }
  | { type: "card"; problem: string | null; run: string | null }
  | { type: "problem"; id: string };

type Options = {
  campaign: CampaignBoard;
  problems: readonly ProblemLook[];
  /** Goes to a card that has just been added. */
  onAdded: (card: string) => void;
  /** Gives the focus to the board, and says whether it did. */
  onClosed: () => boolean;
};

const typing = (target: EventTarget | null) =>
  target instanceof Element && target.matches("input, textarea, [contenteditable]");

export function useAdding({ campaign, problems, onAdded, onClosed }: Options) {
  const { change, upload, fillIn } = useActions();
  const { fills } = useBackend().parts;
  const { file: said } = words;
  /** What is said once files are added. */
  const done = fills ? said.withAi : said.alone;
  const [asked, setAsked] = useState<Asked | null>(null);
  const { nodes } = campaign.board;
  const nameOf = (id: string) => nodes[id]?.content.title || nodes[id]?.content.body || "";

  /** The AI reads it while everything else goes on. */
  const read = async (id: string, name: string) => {
    if (!fills) return;
    const filled = await fillIn(id);
    if (!filled) return;
    const { campaign: now, better } = filled;
    if (!now.board.nodes[id]) return;
    const loose = !Object.values(now.board.links).some((link) => link?.from === id);
    if (better) {
      const card = now.board.nodes[better]?.content.title ?? "";
      toast({
        message: fill(said.better, { name, card }),
        actions: [
          {
            label: said.move,
            run: () => {
              void change(moveFileOps(now, id, better), fill(said.moved, { card })).then((ok) =>
                ok ? fillIn(id) : null,
              );
            },
          },
        ],
      });
    } else if (loose) toast({ message: fill(said.stays, { name }) });
  };

  const save = async (files: { file: NewFile; form: FileForm }[], message: string) => {
    const sent = await upload(
      files.map(({ file, form }) => ({ file: file.file, run: runOf(campaign, form.card) })),
    );
    if (!sent) return false;
    const added = files.map(({ file, form }, index) => {
      const id = newId();
      const content = file.shows(sent[index] ?? "");
      return { id, name: file.name, ops: addOps(campaign, { id, name: file.name, content }, form) };
    });
    const saved = await change(
      added.flatMap(({ ops }) => ops),
      message,
    );
    if (saved) for (const { id, name } of added) void read(id, name);
    return saved;
  };

  const addFiles = async (chosen: readonly File[], card: string | null) => {
    const kind = card ? nodes[card]?.content.kind.type : undefined;
    const into = kind && takesFiles(kind) ? card : null;
    if (!fills && campaign.runs.length === 0) {
      toast({ message: said.noRun });
      return;
    }
    const all = await Promise.all(chosen.map((file) => readNewFile(file, said.pasted, fills)));
    const files: NewFile[] = [];
    for (const one of all) {
      if ("refused" in one) toast({ message: fill(said[one.refused], { name: one.name }) });
      else files.push(one);
    }
    const [first, second] = files;
    if (first && !second) setAsked({ type: "file", file: first, card: into });
    if (!second) return;
    // One form after the other would be in the way.
    const form = { card: into, side: null, body: "", strokes: [] };
    const line = fill(into ? done.all : done.allLoose, { count: String(files.length) });
    await save(
      files.map((file) => ({ file, form: { ...form, time: file.time } })),
      line,
    );
  };

  const newCard = (problem: string | null, run: string | null) => {
    setAsked({ type: "card", problem, run });
  };
  const close = () => {
    setAsked(null);
  };

  const onPaste = (event: ClipboardEvent, card: string | null) => {
    const files = [...(event.clipboardData?.files ?? [])];
    if (files.length === 0 || asked || typing(event.target)) return;
    event.preventDefault();
    void addFiles(files, card);
  };

  let dialog: ReactNode = null;
  if (asked?.type === "file") {
    const { file, card } = asked;
    dialog = (
      <FileDialog
        campaign={campaign}
        problems={problems}
        old={false}
        reading={file.reading}
        start={{ name: file.name, card, side: "ai", body: "", time: file.time, strokes: [] }}
        onSave={(form) => {
          setAsked(null);
          void save([{ file, form }], form.card ? done.one : done.loose);
        }}
        onClose={close}
        onClosed={onClosed}
      />
    );
  } else if (asked?.type === "curve") {
    const { curve, run, card } = asked;
    const { file, column, window } = curve;
    dialog = (
      <CurveDialog
        campaign={campaign}
        problems={problems}
        old={false}
        run={run}
        curve={curve}
        start={{ name: column, card, side: "ai", body: "", time: null, strokes: [] }}
        onSave={(form) => {
          setAsked(null);
          const content: EvidenceContent = {
            type: "drawing",
            kind: "curve",
            source: { type: "file", file, lines: [], columns: [column], window, highlight: [] },
          };
          // It stays about its own run, also when the form puts it on a card of another one.
          const added = { id: newId(), name: column, content, run };
          void change(addOps(campaign, added, form), form.card ? done.one : done.loose);
        }}
        onClose={close}
        onClosed={onClosed}
      />
    );
  } else if (asked?.type === "loose" || asked?.type === "change") {
    const id = asked.type === "loose" ? asked.id : asked.file.id;
    const known = asked.type === "change" ? asked.file : null;
    const content = nodes[id]?.content;
    if (content?.kind.type === "evidence") {
      const { time, strokes } = content.kind;
      const side = known ? (known.side ?? "neither") : "ai";
      dialog = (
        <KnownFileDialog
          key={id}
          id={id}
          campaign={campaign}
          problems={problems}
          old={known !== null}
          start={{ name: content.title, card: asked.card, side, body: content.body, time, strokes }}
          onSave={(form) => {
            setAsked(null);
            const ops = changeOps(campaign, id, known, form);
            if (known) {
              if (ops.length > 0) void change(ops, said.saved);
              return;
            }
            const saved =
              ops.length > 0
                ? change(ops, form.card ? done.one : done.loose)
                : Promise.resolve(true);
            void saved.then((ok) => {
              if (ok) void read(id, content.title);
            });
          }}
          onClose={close}
          {...(known ? {} : { onClosed })}
        />
      );
    }
  } else if (asked?.type === "card") {
    dialog = (
      <NewCard
        campaign={campaign}
        problems={problems}
        problem={asked.problem}
        run={asked.run}
        onAdd={(ops: Op[], id) => {
          setAsked(null);
          // It shows before the server has it. Later, this would close what was opened since.
          onAdded(id);
          void change(ops, words.card.added);
        }}
        onClose={close}
      />
    );
  } else if (asked) {
    const problem = problems.find(({ id }) => id === asked.id);
    dialog = problem ? (
      <ProblemDialog
        problem={problem}
        problems={problems}
        onSave={(op, message) => {
          setAsked(null);
          void change([op], message);
        }}
        onClose={close}
      />
    ) : null;
  }

  return {
    dialog,
    // Its problem can be gone, and the dialog with it.
    asking: dialog !== null,
    addFiles: (files: readonly File[], card: string | null) => void addFiles(files, card),
    newCard,
    /** A loose file and the card it goes on. */
    putOn: (id: string, card: string) => {
      const kind = nodes[card]?.content.kind.type;
      if (isFile(campaign, id) && kind && takesFiles(kind)) setAsked({ type: "loose", id, card });
      else toast({ message: words.loose.cantHold });
    },
    addCurve: (curve: CurveChoice, run: string, card: string) => {
      setAsked({ type: "curve", curve, run, card });
    },
    changeFile: (file: FileLook, card: string) => {
      setAsked({ type: "change", file, card });
    },
    checked: (file: FileLook) => void change(rightOps(campaign, file), said.checked),
    editProblem: (id: string) => {
      setAsked({ type: "problem", id });
    },
    onPaste,
    nameOf,
  };
}

/** A screenshot pasted anywhere, on the card that is open. */
export function usePaste(
  /** Null where no file can be added. */
  onPaste: ((event: ClipboardEvent, card: string | null) => void) | null,
  card: string | null,
) {
  const paste = useEffectEvent((event: ClipboardEvent) => {
    onPaste?.(event, card);
  });
  useEffect(() => {
    const listen = (event: ClipboardEvent) => {
      paste(event);
    };
    addEventListener("paste", listen);
    return () => {
      removeEventListener("paste", listen);
    };
  }, []);
}
