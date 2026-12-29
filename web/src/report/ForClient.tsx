import type { CampaignBoard } from "../api/board";
import type { Choosable, Doubt, Report } from "../api/report";
import { detailOf } from "../board/detail";
import { waitingOf } from "../board/proposals";
import { fill, text } from "../text/en";
import { counted, hour } from "../text/when";
import { AskToShow } from "../ui/AskToShow";
import { Button } from "../ui/Button";
import { Icon } from "../ui/Icon";
import { PanelPart } from "../ui/SidePanel";
import { CheckRow } from "./CheckRow";

const words = text.report.client;
const { askToShow } = text.board;

export type ClientActions = {
  /** Asks first. `by` gets the focus back. */
  onShow: (choices: readonly Choosable[], by: HTMLElement) => void;
  onHide: (choice: Choosable) => void;
  /** Someone has checked it. */
  onCheck: (choice: Choosable) => Promise<unknown>;
  /** Answers the AI. */
  onAnswer: (proposal: string, yes: boolean, card: string, by: HTMLElement) => void;
  /** Mentions it, or takes that out again. */
  onNameGap: (named: boolean) => void;
  /** Goes to a paragraph. */
  onGoTo: (sentence: string) => void;
};

function doubtLine(doubt: Doubt): string {
  if (doubt.type === "gap") {
    const { name, from, to } = doubt;
    return fill(words.doubts.gap, { run: name, from: hour(from), to: hour(to) });
  }
  return fill(words.doubts[doubt.type], { title: doubt.title });
}

function Doubts({ report, onNameGap, onGoTo }: { report: Report } & ClientActions) {
  if (!report.client) return null;
  const { doubts, gapNamed } = report.client;
  const isNamed = doubts.some(({ type }) => type === "named");
  return (
    <PanelPart title={words.before}>
      <ul aria-live="polite" className="flex flex-col gap-3">
        {doubts.map((doubt) => (
          <li key={doubtLine(doubt)} className="flex gap-2">
            <span className="mt-0.5 text-symptom">
              <Icon name="warning" />
            </span>
            <div className="flex min-w-0 flex-col items-start gap-2 wrap-anywhere">
              {doubtLine(doubt)}
              {doubt.type === "gap" ? (
                <Button
                  size="s"
                  onClick={() => {
                    onNameGap(true);
                  }}
                >
                  {words.doubts.nameGap}
                </Button>
              ) : null}
              {doubt.type === "named" ? (
                <Button
                  size="s"
                  onClick={() => {
                    onGoTo(doubt.sentence);
                  }}
                >
                  {words.doubts.goTo}
                </Button>
              ) : null}
            </div>
          </li>
        ))}
        {gapNamed ? (
          <li className="flex gap-2">
            <span className="mt-0.5 text-good">
              <Icon name="check" />
            </span>
            <div className="flex flex-col items-start gap-2">
              {words.doubts.gapNamed}
              <Button
                size="s"
                onClick={() => {
                  onNameGap(false);
                }}
              >
                {words.doubts.unnameGap}
              </Button>
            </div>
          </li>
        ) : null}
        {isNamed ? null : (
          <li className="flex gap-2">
            <span className="mt-0.5 text-good">
              <Icon name="check" />
            </span>
            {words.doubts.noNames}
          </li>
        )}
      </ul>
    </PanelPart>
  );
}

/** The AI wants to show something that isn't shown. */
function Asking({ campaign, onAnswer }: { campaign: CampaignBoard } & ClientActions) {
  return waitingOf(campaign, []).map(({ id, card, change, what, publish, why, stale }) => {
    // A connection or a name is asked for on the board.
    const detail = card && !change ? detailOf(campaign, card) : null;
    if (!card || what !== "publish" || !publish || !detail || detail.level === "public")
      return null;
    return (
      <section
        key={id}
        aria-label={words.asks}
        className="mb-6 rounded-m border-notice border-symptom p-3"
      >
        <h3 className="mb-2 font-semibold">{words.asks}</h3>
        <AskToShow
          words={askToShow}
          what={detail.title}
          why={why}
          impact={publish.impact}
          ifHidden={publish.ifHidden}
        />
        <div className="mt-3 flex flex-wrap gap-2">
          <Button
            look="main"
            disabled={stale}
            onClick={({ currentTarget }) => {
              onAnswer(id, true, card, currentTarget);
            }}
          >
            {askToShow.accept}
          </Button>
          <Button
            onClick={({ currentTarget }) => {
              onAnswer(id, false, card, currentTarget);
            }}
          >
            {askToShow.deny}
          </Button>
        </div>
      </section>
    );
  });
}

function hintOf({ kind: type, shown, checked }: Choosable): string {
  const kind = text.board.kinds[type];
  if (checked) return kind;
  return fill(shown ? words.old : words.unchecked, { kind });
}

type Props = { campaign: CampaignBoard; report: Report } & ClientActions;

/** Which findings and recommendations the client sees, and what to look at before it goes out. */
export function ForClient(props: Props) {
  const { report, onShow, onHide, onCheck } = props;
  const choices = report.client?.choices ?? [];
  const ready = choices.filter(({ shown, checked }) => checked && !shown);
  return (
    <>
      <p className="mb-2 text-ink-muted">{words.how}</p>
      {ready.length > 1 ? (
        <div className="my-3">
          <Button
            look="main"
            onClick={({ currentTarget }) => {
              onShow(ready, currentTarget);
            }}
          >
            {counted(words.showReady, ready.length)}
          </Button>
        </div>
      ) : null}
      <ul className="mb-6 flex flex-col">
        {choices.map((choice) => {
          return (
            <li key={choice.card} className="border-t border-border-soft">
              <CheckRow
                label={choice.title}
                hint={hintOf(choice)}
                ticked={choice.shown}
                disabled={!choice.checked && !choice.shown}
                onCheck={choice.checked || choice.shown ? undefined : async () => onCheck(choice)}
                onChange={(ticked, box) => {
                  if (ticked) onShow([choice], box);
                  else onHide(choice);
                }}
              />
            </li>
          );
        })}
      </ul>
      <Asking {...props} />
      <Doubts {...props} />
    </>
  );
}
