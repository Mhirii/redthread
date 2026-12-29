/* What the first tab of the opened card shows. */
import { useState } from "react";

import type { CurveChoice } from "../api/board";
import type { AnalysisResult } from "../generated/analysis/AnalysisResult";
import type { BeforeAfter } from "../generated/board/BeforeAfter";
import { fill, LOCALE, text } from "../text/en";
import { Bars } from "../ui/Bars";
import { Button } from "../ui/Button";
import { ChooseFiles } from "../ui/DropArea";
import { Icon } from "../ui/Icon";
import { Menu } from "../ui/Menu";
import { PanelPart } from "../ui/SidePanel";
import { Table } from "../ui/Table";
import { ROWS_FIRST } from "../theme/sizes";
import { takesFiles } from "./adding";
import { useBackend } from "./backend";
import { Clock } from "./Clock";
import type { Detail, ErrorLook, FileLook, Neighbour } from "./detail";
import { EvidenceFile, FileSide } from "./EvidenceFile";
import { inOrder } from "./hands";
import { useNumeral } from "./numeral";

const words = text.board.panel;
const number = new Intl.NumberFormat(LOCALE);

type ValuesProps = {
  values: readonly BeforeAfter[];
  to: "should" | "did";
  several?: boolean | undefined;
};

function Values({ values, to, several }: ValuesProps) {
  const should = to === "should";
  const title = should ? words.change : words.changed;
  return (
    <PanelPart title={title} repeats={several}>
      <Table
        words
        label={title}
        columns={[words.what, should ? words.now : words.before, words.after]}
        rows={values.map(({ what, before, after }) => ({
          id: what,
          name: what,
          cells: [{ value: before }, { value: after, strong: true }],
        }))}
      />
    </PanelPart>
  );
}

function filesLine(files: readonly FileLook[]): string {
  const count = (side: FileLook["side"], line: string) => {
    const found = files.filter((file) => file.side === side).length;
    return found > 0 ? fill(line, { count: String(found) }) : null;
  };
  const { files: lines } = words;
  const parts = [
    count("for", lines.for),
    count("against", lines.against),
    files.some(({ side }) => side) ? count(null, lines.neither) : lines.title,
  ];
  return parts.filter(Boolean).join(", ");
}

export type FileEdit = {
  onRight: (file: FileLook) => void;
  onChange: (file: FileLook) => void;
};

/** What nobody has checked yet, and the two ways to do it. */
export function Guessed({ file, edit }: { file: FileLook; edit: FileEdit }) {
  const { file: said } = text.board.adding;
  const { guessed, time } = file;
  const change = (
    <Button
      size="s"
      onClick={() => {
        edit.onChange(file);
      }}
    >
      {said.changeIt}
    </Button>
  );
  if (guessed.length === 0) return <div className="mt-2 flex justify-end">{change}</div>;
  const onlyName = guessed.every((guess) => guess === "time") && time?.source === "file_name";
  return (
    <div className="mt-2 flex flex-wrap items-center gap-2 rounded-m border border-dashed border-border-field px-3 py-2">
      <span className="flex flex-1 items-center gap-2 text-sm text-ink-muted">
        <Icon name={onlyName ? "clock" : "robot"} />
        {onlyName ? said.guessedName : said.guessed}
      </span>
      <Button
        size="s"
        onClick={() => {
          edit.onRight(file);
        }}
      >
        {said.right}
      </Button>
      {change}
    </div>
  );
}

type FilesProps = {
  files: readonly FileLook[];
  shown: string | null;
  onShow: (file: string) => void;
  edit: FileEdit | null;
};

function Files({ files, shown, onShow, edit }: FilesProps) {
  const numeral = useNumeral();
  const at = Math.max(
    0,
    files.findIndex(({ id }) => id === shown),
  );
  const large = files[at];
  if (!large) return null;
  return (
    <PanelPart part="files" title={filesLine(files)}>
      <div className="file px-3 py-2">
        <EvidenceFile key={large.id} file={large} number={at + 1} />
      </div>
      {edit ? <Guessed file={large} edit={edit} /> : null}
      <ul className="mt-2">
        {files.map(({ id, title, body, side }, index) => (
          <li key={id} className="border-t border-border-soft">
            <button
              type="button"
              aria-pressed={index === at}
              data-file={id}
              onClick={() => {
                onShow(id);
              }}
              className="flex w-full cursor-pointer gap-3 px-2 py-2 text-left hover:tint-hover aria-pressed:bg-surface-selected"
            >
              <span aria-hidden="true" className="title w-8 flex-none text-lg">
                {numeral(index + 1)}
              </span>
              <span className="min-w-0 flex-1 wrap-anywhere">
                <span className="block font-semibold">{title}</span>
                <span className="block text-sm text-ink-muted">{body}</span>
              </span>
              <FileSide side={side} />
            </button>
          </li>
        ))}
      </ul>
    </PanelPart>
  );
}

type NeighboursProps = {
  neighbours: readonly Neighbour[];
  onOpen: (card: string) => void;
  /** Null for a suggestion, which has to be decided on first, and on a board that can't change. */
  onConnect: (() => void) | null;
};

function Neighbours({ neighbours, onOpen, onConnect }: NeighboursProps) {
  return (
    <PanelPart title={words.connected}>
      <ul>
        {neighbours.map(({ link, card, kind, name, ruledOut, relation }) => (
          <li key={link} className="border-t border-border-soft">
            <button
              type="button"
              data-kind-colour={kind}
              onClick={() => {
                onOpen(card);
              }}
              className="flex w-full cursor-pointer items-center gap-2 px-2 py-2 text-left hover:tint-hover"
            >
              <span className="kind-ink flex-none">
                <Icon name={kind} />
                <span className="sr-only">{text.board.kinds[kind]}</span>
              </span>
              <span className={`min-w-0 flex-1 wrap-anywhere ${ruledOut ? "line-through" : ""}`}>
                {name}
              </span>
              <span className="flex-none text-sm text-ink-muted">{relation}</span>
            </button>
          </li>
        ))}
      </ul>
      {onConnect ? (
        <div className="mt-2">
          <Button onClick={onConnect}>{text.board.connect.name}</Button>
        </div>
      ) : null}
    </PanelPart>
  );
}

/** The number without the failures it explains, beside the full one. */
export const Without = ({ children }: { children: string }) => (
  <p className="font-ui text-sm font-normal text-ink-muted">{children}</p>
);

/** Of a long list, the first few until someone asks for all. */
function useFew<Row>(rows: readonly Row[], short: boolean, whole = false) {
  const [all, setAll] = useState(whole);
  const isLong = short && rows.length > ROWS_FIRST;
  return {
    few: isLong && !all ? rows.slice(0, ROWS_FIRST) : rows,
    more: isLong ? (
      <div className="mt-1">
        <Button
          size="s"
          look="quiet"
          onClick={() => {
            setAll(!all);
          }}
        >
          {all ? words.showFewer : words.showAll}
        </Button>
      </div>
    ) : null,
  };
}

type Look = {
  /** Others beside it have the same title. */
  several?: boolean | undefined;
  /** Long lists start with a few. The client reads all of them. */
  short?: boolean | undefined;
};

const NO_ELEMENTS: AnalysisResult["elements"] = [];

/** Which opening of the card led to its failures. Then all of them show. */
type Whole = { whole?: number | null | undefined; elements?: AnalysisResult["elements"] };

function Affected({ names, several, short = false }: Look & { names: readonly string[] }) {
  const { few, more } = useFew(names, short);
  return (
    <PanelPart title={words.affected} repeats={several}>
      {/* oxlint-disable-next-line jsx-a11y/no-redundant-roles -- without its dots, Safari takes it for no list */}
      <ul role="list" aria-label={words.affected}>
        {few.map((name) => (
          <li key={name} className="border-t border-border-soft px-2 py-1.5 wrap-anywhere">
            {name}
          </li>
        ))}
      </ul>
      {more}
    </PanelPart>
  );
}

function Failed({
  failed,
  several,
  short = false,
  whole,
  elements = NO_ELEMENTS,
}: Look & Whole & Pick<Detail, "failed">) {
  const rows = short ? inOrder(failed, elements) : failed;
  const { few, more } = useFew(rows, short, Boolean(whole));
  const skips = failed.some(({ skipped }) => skipped);
  return (
    <PanelPart part="failed" title={words.failed} repeats={several}>
      <Table
        label={words.failed}
        columns={[words.action, words.failures, ...(skips ? [words.skipped] : [])]}
        rows={few.map(({ id, name, count, skipped = 0 }) => ({
          id,
          name,
          cells: [
            { value: number.format(count), wrong: count > 0 },
            ...(skips ? [{ value: number.format(skipped) }] : []),
          ],
        }))}
      />
      {more}
    </PanelPart>
  );
}

type ErrorsProps = {
  title: string;
  errors: readonly ErrorLook[];
  cutOff?: string | null;
  /** They failed because of something else. */
  later?: boolean;
  several?: boolean | undefined;
};

/** The codes with what they said and how often. */
function Errors({ title, errors, cutOff, later = false, several }: ErrorsProps) {
  const most = Math.max(...errors.map(({ failures }) => failures), 1);
  return (
    <PanelPart title={title} repeats={several}>
      {errors.length > 0 ? (
        <Bars
          label={title}
          bars={errors.map(({ code, message, failures }) => ({
            id: code,
            name: code || words.codes.none,
            note: message,
            value: number.format(failures),
            share: failures / most,
            over: !later,
          }))}
        />
      ) : null}
      {cutOff ? <p className="mt-2">{cutOff}</p> : null}
    </PanelPart>
  );
}

function Phases({ phases, several }: Pick<Detail, "phases"> & Pick<Look, "several">) {
  const { title } = words.phases;
  return (
    <PanelPart title={title} repeats={several}>
      {/* oxlint-disable-next-line jsx-a11y/no-redundant-roles -- without its dots, Safari takes it for no list */}
      <ul role="list" aria-label={title}>
        {phases.map(({ id, name, from, to }) => (
          <li key={id}>
            <span>{name}</span>
            {/* The time is that of the phase, and not when the problem began. */}
            <span className="text-ink-muted tabular-nums">{fill(words.during, { from, to })}</span>
          </li>
        ))}
      </ul>
    </PanelPart>
  );
}

/** What belongs to the card itself, and is shown to the client with it. */
export function Facts({
  detail,
  several,
  short,
  whole,
  elements = NO_ELEMENTS,
}: Look & Whole & { detail: Detail }) {
  const { kind, answer, bars, failed, affected, phases, values, effort } = detail;
  const { codes, cutOff } = detail;
  return (
    <>
      {phases.length > 0 ? <Phases phases={phases} several={several} /> : null}
      {answer ? (
        <PanelPart title={words.answer} repeats={several}>
          <p className="wrap-anywhere">{answer}</p>
        </PanelPart>
      ) : null}
      {codes.first.length > 0 || cutOff ? (
        <Errors title={words.codes.title} errors={codes.first} cutOff={cutOff} several={several} />
      ) : null}
      {bars ? (
        <PanelPart title={words.everyRun} repeats={several}>
          <Bars label={words.everyRun} bars={bars.bars} overWords={words.over} mark={bars.mark} />
          {/* The panel says it beside the number. */}
          {bars.limit && !short ? (
            <p className="mt-2 text-sm text-ink-muted">{bars.limit}</p>
          ) : null}
        </PanelPart>
      ) : null}
      {affected.length > 0 ? <Affected names={affected} several={several} short={short} /> : null}
      {codes.later.length > 0 ? (
        <Errors title={words.codes.later} errors={codes.later} later several={several} />
      ) : null}
      {failed.length > 0 ? (
        <Failed
          key={whole}
          failed={failed}
          several={several}
          short={short}
          whole={whole}
          elements={elements}
        />
      ) : null}
      {values.length > 0 ? (
        <Values
          several={several}
          values={values}
          to={kind === "recommendation" ? "should" : "did"}
        />
      ) : null}
      {effort ? <p className="mb-6">{fill(words.effort, { effort })}</p> : null}
    </>
  );
}

type Props = {
  detail: Detail;
  shown: string | null;
  /** Which opening led to all that failed. */
  whole: number | null;
  elements: AnalysisResult["elements"];
  onShow: (file: string) => void;
  onOpen: (card: string) => void;
  /** These three are null on a board that can't be changed that way. */
  onConnect: (() => void) | null;
  onFiles: ((files: File[]) => void) | null;
  edit: FileEdit | null;
  /** Those that can be added. */
  curves: readonly CurveChoice[];
  onCurve: (curve: CurveChoice) => void;
};

/** Which of the curves in the metrics of the run belongs under this card. */
export function AddCurve({ curves, onCurve }: Pick<Props, "curves" | "onCurve">) {
  if (curves.length === 0) return null;
  const { curve: open, curveOf } = text.board.adding.file;
  const isOneFile = new Set(curves.map(({ file }) => file)).size === 1;
  return (
    <Menu
      rows={curves.map((curve) => ({
        id: `${curve.file} ${curve.column}`,
        words: isOneFile ? curve.column : fill(curveOf, { column: curve.column, name: curve.from }),
        onPick: () => {
          onCurve(curve);
        },
      }))}
    >
      <Button>{open}</Button>
    </Menu>
  );
}

export function PanelEvidence({
  detail,
  shown,
  whole,
  onShow,
  onOpen,
  onConnect,
  ...props
}: Props) {
  const { onFiles, edit, curves, onCurve, elements } = props;
  const { parts } = useBackend();
  const { why, bars, failed, affected, phases, values, files, neighbours } = detail;
  const { kind, settle, ruledOut, answer, effort } = detail;
  const shows = [why, bars, settle, ruledOut, answer, effort].some(Boolean);
  const lists = [failed, affected, phases, values, files, neighbours].some(
    ({ length }) => length > 0,
  );
  const canConnect = onConnect !== null && !detail.suggested && kind !== "note";
  if (!shows && !lists && !canConnect) return <p className="text-ink-muted">{words.files.none}</p>;
  return (
    <>
      {why ? (
        <PanelPart title={words.why}>
          <p data-kind-colour={kind} className="kind-box wrap-anywhere">
            {why}
          </p>
        </PanelPart>
      ) : null}
      {ruledOut ? (
        <PanelPart title={words.ruledOut}>
          <p className="wrap-anywhere">{ruledOut}</p>
        </PanelPart>
      ) : null}
      {/* A question that can be answered shows it above. */}
      <Facts
        short
        whole={whole}
        elements={elements}
        detail={parts.change && kind === "open_question" ? { ...detail, answer: "" } : detail}
      />
      {files.length > 0 ? <Files files={files} shown={shown} onShow={onShow} edit={edit} /> : null}
      {onFiles && !detail.suggested && takesFiles(kind) ? (
        <div className="mb-6 flex flex-wrap gap-2">
          <ChooseFiles onFiles={onFiles}>{text.board.adding.file.attach}</ChooseFiles>
          <AddCurve curves={curves} onCurve={onCurve} />
        </div>
      ) : null}
      <Clock files={files} moment={detail.moment} />
      {settle ? (
        <PanelPart title={words.settle}>
          <p className="wrap-anywhere">{settle}</p>
        </PanelPart>
      ) : null}
      {neighbours.length > 0 || canConnect ? (
        <Neighbours
          neighbours={neighbours}
          onOpen={onOpen}
          onConnect={canConnect ? onConnect : null}
        />
      ) : null}
    </>
  );
}
