/* What does this file show? Nothing in here has to be answered. */
import { useState } from "react";

import type { CampaignBoard, CurveChoice } from "../api/board";
import type { Reading } from "../api/evidence";
import type { ObservedTime } from "../generated/board/ObservedTime";
import type { Stroke } from "../generated/board/Stroke";
import { fill, text } from "../text/en";
import { Button } from "../ui/Button";
import { FormDialog } from "../ui/FormDialog";
import { Pick } from "../ui/Pick";
import { Select } from "../ui/Select";
import { TextField } from "../ui/TextField";
import { type FileForm, takesFiles, takesSide, typedTime } from "./adding";
import { useBackend, useCurve, useReading } from "./backend";
import { ShowReading } from "./EvidenceFile";
import { clockText, type ProblemLook } from "./look";
import { Sketch } from "./Sketch";

const words = text.board.adding.file;
const NONE = "none";
const SIDES = { ai: null, for: "for", against: "against", neither: "neither" } as const;
type SideName = keyof typeof SIDES;
const ICONS = { ai: "robot", for: "check", against: "close", neither: "note" } as const;

export type FileStart = {
  name: string;
  card: string | null;
  side: SideName;
  body: string;
  time: ObservedTime | null;
  strokes: Stroke[];
};

type Props = {
  campaign: CampaignBoard;
  problems: readonly ProblemLook[];
  start: FileStart;
  /** It lies under a card already, and stays there. */
  old: boolean;
  /** Null while it is being read. */
  reading: Reading | null;
  onSave: (form: FileForm) => void;
  onClose: () => void;
  onClosed?: () => boolean;
};

export function FileDialog({ campaign, problems, start, old, reading, onSave, ...props }: Props) {
  const { fills } = useBackend().parts;
  const known = start.time ? clockText(start.time.window.start) : "";
  const [card, setCard] = useState(start.card ?? NONE);
  const [side, setSide] = useState<SideName>(start.side);
  const [body, setBody] = useState(start.body);
  const [time, setTime] = useState(known);
  const [strokes, setStrokes] = useState(start.strokes);
  const [badTime, setBadTime] = useState(false);
  const kind = campaign.board.nodes[card]?.content.kind.type;
  const answers = kind === "open_question";
  // Without a card there is nothing to speak for or against. And nothing can speak against a symptom: it was measured.
  const sides = (["ai", "for", "against", "neither"] as const).filter((name) => {
    const chosen = SIDES[name];
    return chosen ? !kind || takesSide(kind, chosen) : !old && fills;
  });
  const chosenSide = sides.includes(side) ? side : side === "ai" ? null : "neither";
  const onSubmit = () => {
    const into = card === NONE ? null : card;
    const about = { campaign, card: into, known: start.time };
    const read = time === known ? start.time : typedTime(time, about);
    if (read === undefined) {
      setBadTime(true);
      return;
    }
    onSave({
      card: into,
      side: chosenSide && SIDES[chosenSide],
      body: body.trim(),
      time: read,
      strokes,
    });
  };
  const guess = start.time && time === known ? guessOf(start.time) : null;
  return (
    <FormDialog
      wide
      title={fill(old ? words.change : words.title, { name: start.name })}
      submit={old ? words.save : words.add}
      submitKey={words.enter}
      cancel={words.cancel}
      onSubmit={onSubmit}
      {...(old || !fills ? {} : { hint: words.hurry })}
      {...props}
    >
      <div className="grid gap-6 form:grid-cols-2">
        <div>
          <div className="file px-3 py-2">
            <Sketch
              strokes={strokes}
              onDraw={(stroke) => {
                setStrokes([...strokes, stroke]);
              }}
            >
              <ShowReading name={start.name} reading={reading} strokes={[]} small />
            </Sketch>
          </div>
          <div className="mt-2 flex min-h-(--control-s) items-center justify-between gap-2 text-sm text-ink-muted">
            {words.draw}
            {strokes.length > 0 ? (
              <Button
                size="s"
                onClick={() => {
                  setStrokes([]);
                }}
              >
                {words.erase}
              </Button>
            ) : null}
          </div>
        </div>
        <div className="grid content-start gap-4">
          {old ? null : (
            <Select
              field
              label={words.goesOn}
              chosen={card}
              onChoose={setCard}
              options={[
                { value: NONE, name: fills ? words.find : words.noCard },
                ...problems.flatMap(({ name, cards }) =>
                  cards.flatMap((one) =>
                    one.state !== "suggested" && takesFiles(one.kind)
                      ? [{ value: one.id, name: one.title || one.body, hint: name }]
                      : [],
                  ),
                ),
              ]}
            />
          )}
          {answers || (!kind && !old) ? null : (
            <Pick
              label={words.speaks}
              chosen={chosenSide}
              onChoose={setSide}
              options={sides.map((value) => ({ value, name: words[value], icon: ICONS[value] }))}
            />
          )}
          <TextField
            label={answers ? words.answer : words.shows}
            lines={3}
            value={body}
            placeholder={old || !fills ? "" : words.leave}
            onChange={(event) => {
              setBody(event.target.value);
            }}
          />
          <TextField
            label={words.time}
            value={time}
            placeholder={words.noTime}
            {...(guess ? { guess } : {})}
            error={badTime ? words.badTime : null}
            onChange={(event) => {
              setTime(event.target.value);
              setBadTime(false);
            }}
          />
        </div>
      </div>
    </FormDialog>
  );
}

/** Where a time comes from, if no person said it. */
export const guessOf = ({ source }: ObservedTime) =>
  source === "human" ? null : words.from[source];

/** For a curve that isn't on the board yet. */
export function CurveDialog({
  run,
  curve,
  ...props
}: Omit<Props, "reading"> & { run: string; curve: CurveChoice }) {
  const { data } = useCurve(run, curve);
  return <FileDialog {...props} reading={data ?? null} />;
}

/** For a file that is on the board. */
export function KnownFileDialog({ id, ...props }: Omit<Props, "reading"> & { id: string }) {
  const version = props.campaign.board.nodes[id]?.content_seq ?? 0;
  const { data } = useReading({ id, version });
  return <FileDialog {...props} reading={data ?? null} />;
}
