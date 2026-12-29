import { useRef, useState } from "react";

import type { CampaignBoard } from "../api/board";
import { useActions } from "../board/backend";
import { fill, text } from "../text/en";
import { counted } from "../text/when";
import { Button } from "../ui/Button";
import { useConfirm } from "../ui/Confirm";
import { FormDialog } from "../ui/FormDialog";
import { toast } from "../ui/toast";
import { CheckRow } from "./CheckRow";
import { chosenOf, comingAlong, type HiddenCard, hiddenCards } from "./hiddenCards";
import { showing } from "./showing";

const words = text.report.client;
const { many } = words;
const { publish, saved, check } = text.board.panel;

type ListProps = {
  cards: readonly HiddenCard[];
  ticked: ReadonlySet<string>;
  onChange: (ticked: Set<string>) => void;
  /** Someone has checked this card. */
  onCheck: (card: string) => Promise<unknown>;
};

/** What a row says under its name. */
function hintOf(card: HiddenCard, bringer: HiddenCard | undefined, nameOf: (id: string) => string) {
  const { kind, blocked, brings, stays } = card;
  const names = (ids: readonly string[]) => ids.map(nameOf).join(", ");
  const lines = [
    kind === "root_cause" || kind === "symptom" ? "" : `${text.board.kinds[kind]}.`,
    blocked ? `${blocked === "unconfirmed" ? check.confirmFirst : check.checkFirst}.` : "",
    bringer ? fill(many.comesWith, { card: bringer.name }) : "",
    brings.length > 0 ? fill(many.brings, { cards: names(brings) }) : "",
    stays.length > 0 ? fill(many.stays, { cards: names(stays) }) : "",
  ];
  return lines.filter(Boolean).join(" ");
}

function CardTicks({ cards, ticked, onChange, onCheck }: ListProps) {
  const along = comingAlong(cards, ticked);
  const nameOf = (id: string) => cards.find((card) => card.id === id)?.name ?? "";
  const groups = [
    { title: many.causes, of: cards.filter(({ kind }) => kind === "root_cause") },
    { title: many.symptoms, of: cards.filter(({ kind }) => kind === "symptom") },
    {
      title: many.others,
      of: cards.filter(({ kind }) => kind !== "root_cause" && kind !== "symptom"),
    },
  ];
  return groups.map(({ title, of }) =>
    of.length > 0 ? (
      <fieldset key={title} className="mb-4 last:mb-0">
        <legend className="font-semibold">{title}</legend>
        {of.map((card) => {
          const { id, name, blocked } = card;
          const bringer = ticked.has(id) ? undefined : along.get(id);
          const hint = hintOf(card, bringer, nameOf);
          return (
            <div key={id} className="border-b border-border-soft last:border-b-0">
              <CheckRow
                label={name}
                {...(hint ? { hint } : {})}
                ticked={!blocked && (ticked.has(id) || bringer !== undefined)}
                disabled={blocked !== null || bringer !== undefined}
                onCheck={blocked === "unchecked" ? async () => onCheck(id) : undefined}
                onChange={(on) => {
                  const next = new Set(ticked);
                  if (on) next.add(id);
                  else next.delete(id);
                  onChange(next);
                }}
              />
            </div>
          );
        })}
      </fieldset>
    ) : null,
  );
}

type DialogProps = ListProps & {
  onContinue: () => void;
  onClose: () => void;
  onClosed: () => boolean;
};

/** Which cards the client should see. Nothing is shown here yet. */
export function ShowManyDialog({ onContinue, ...all }: DialogProps) {
  const { cards, ticked, onChange, onCheck, ...props } = all;
  const [isMissing, setMissing] = useState(false);
  const causes = cards.filter(({ kind, blocked }) => kind === "root_cause" && !blocked);
  const count = chosenOf(cards, ticked).length;
  return (
    <FormDialog
      wide
      title={many.title}
      hint={many.how}
      submit={many.next}
      cancel={many.cancel}
      onSubmit={() => {
        if (count > 0) onContinue();
        else setMissing(true);
      }}
      {...props}
    >
      <div className="mb-3 flex flex-wrap items-center gap-3">
        {causes.length > 0 ? (
          <Button
            onClick={() => {
              onChange(new Set([...ticked, ...causes.map(({ id }) => id)]));
            }}
          >
            {many.allCauses}
          </Button>
        ) : null}
        <output className="text-ink-muted">
          {isMissing && count === 0 ? many.none : counted(many.count, count)}
        </output>
      </div>
      <div className="max-h-100 overflow-y-auto rounded-m border border-border-control px-3 py-2">
        <CardTicks cards={cards} ticked={ticked} onChange={onChange} onCheck={onCheck} />
      </div>
    </FormDialog>
  );
}

/** Shows many cards to the client in one step. Each still has to be checked by a person before. */
export function ShowMany({ campaign }: { campaign: CampaignBoard }) {
  const button = useRef<HTMLSpanElement>(null);
  const [isOpen, setOpen] = useState(false);
  const [ticked, setTicked] = useState<ReadonlySet<string>>(new Set());
  const { change } = useActions();
  const { ask, dialog } = useConfirm();
  const cards = hiddenCards(campaign);
  /** The next dialog has the focus then. */
  const isAsking = useRef(false);

  const askFor = () => {
    const by = button.current?.querySelector("button");
    if (!by) return;
    const shows = chosenOf(cards, ticked);
    const { ops, details } = showing(campaign, [{ shows }], []);
    const isOne = shows.length === 1;
    const count = String(shows.length);
    // The links go first, because they can't be seen without their cards.
    const back = ops
      .map(({ item }) => ({ type: "set_level", item, level: "internal" }) as const)
      .toReversed();
    const again = {
      label: many.hideAgain,
      run: () => void change(back, saved.wasPublic, false),
    };
    isAsking.current = true;
    setOpen(false);
    ask(
      by,
      {
        title: isOne ? publish.title : fill(words.showAll, { count }),
        consequence: publish.consequence,
        details,
        keep: publish.keep,
        confirm: publish.confirm,
      },
      () => {
        const said = isOne ? saved.public : fill(many.shown, { count });
        // The ticks stay when it didn't work, for example after a colleague's change.
        void change(ops, said, again).then((isDone) => {
          if (isDone) setTicked(new Set());
        });
      },
    );
  };
  return (
    <span ref={button}>
      <Button
        onClick={() => {
          if (cards.length === 0) {
            toast({ message: many.nothing });
            return;
          }
          isAsking.current = false;
          setOpen(true);
        }}
      >
        {many.open}
      </Button>
      {isOpen ? (
        <ShowManyDialog
          cards={cards}
          ticked={ticked}
          onChange={setTicked}
          onCheck={async (id) =>
            change([{ type: "verify", item: { type: "node", id } }], saved.checked)
          }
          onContinue={askFor}
          onClose={() => {
            setOpen(false);
            setTicked(new Set());
          }}
          onClosed={() => isAsking.current}
        />
      ) : null}
      {dialog}
    </span>
  );
}
