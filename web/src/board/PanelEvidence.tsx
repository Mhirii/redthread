/* What the first tab of the opened card shows. */
import type { BeforeAfter } from "../generated/board/BeforeAfter";
import { fill, LOCALE, text } from "../text/en";
import { Bars } from "../ui/Bars";
import { Icon } from "../ui/Icon";
import { PanelPart } from "../ui/SidePanel";
import { Table } from "../ui/Table";
import { Clock } from "./Clock";
import type { Detail, FileLook, Neighbour } from "./detail";
import { EvidenceFile, FileSide } from "./EvidenceFile";
import { numeral } from "./numeral";

const words = text.board.panel;
const number = new Intl.NumberFormat(LOCALE);

function Values({ values, to }: { values: readonly BeforeAfter[]; to: "should" | "did" }) {
  const should = to === "should";
  const title = should ? words.change : words.changed;
  return (
    <PanelPart title={title}>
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

type FilesProps = {
  files: readonly FileLook[];
  shown: string | null;
  onShow: (file: string) => void;
};

function Files({ files, shown, onShow }: FilesProps) {
  const at = Math.max(
    0,
    files.findIndex(({ id }) => id === shown),
  );
  const large = files[at];
  if (!large) return null;
  return (
    <PanelPart title={filesLine(files)}>
      <div className="rounded-m border border-border-control bg-surface-file px-3 py-2">
        <EvidenceFile key={large.id} file={large} number={at + 1} />
      </div>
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

function Neighbours({
  neighbours,
  onOpen,
}: {
  neighbours: readonly Neighbour[];
  onOpen: (card: string) => void;
}) {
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
    </PanelPart>
  );
}

/** What belongs to the card itself, and is shown to the client with it. */
export function Facts({ detail }: { detail: Detail }) {
  const { kind, answer, bars, failed, values, effort } = detail;
  return (
    <>
      {answer ? (
        <PanelPart title={words.answer}>
          <p className="wrap-anywhere">{answer}</p>
        </PanelPart>
      ) : null}
      {bars ? (
        <PanelPart title={words.everyRun}>
          <Bars label={words.everyRun} bars={bars.bars} overWords={words.over} />
          {bars.limit ? <p className="mt-2 text-sm text-ink-muted">{bars.limit}</p> : null}
        </PanelPart>
      ) : null}
      {failed.length > 0 ? (
        <PanelPart title={words.failed}>
          <Table
            label={words.failed}
            columns={[words.action, words.failures]}
            rows={failed.map(({ id, name, count }) => ({
              id,
              name,
              cells: [{ value: number.format(count), wrong: true }],
            }))}
          />
        </PanelPart>
      ) : null}
      {values.length > 0 ? (
        <Values values={values} to={kind === "recommendation" ? "should" : "did"} />
      ) : null}
      {effort ? <p className="mb-6">{fill(words.effort, { effort })}</p> : null}
    </>
  );
}

type Props = {
  detail: Detail;
  shown: string | null;
  onShow: (file: string) => void;
  onOpen: (card: string) => void;
};

export function PanelEvidence({ detail, shown, onShow, onOpen }: Props) {
  const { why, bars, failed, values, files, neighbours } = detail;
  const { kind, settle, ruledOut, answer, effort } = detail;
  const shows = [why, bars, settle, ruledOut, answer, effort].some(Boolean);
  const lists = [failed, values, files, neighbours].some(({ length }) => length > 0);
  if (!shows && !lists) return <p className="text-ink-muted">{words.files.none}</p>;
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
      <Facts detail={detail} />
      {files.length > 0 ? <Files files={files} shown={shown} onShow={onShow} /> : null}
      <Clock files={files} moment={detail.moment} />
      {settle ? (
        <PanelPart title={words.settle}>
          <p className="wrap-anywhere">{settle}</p>
        </PanelPart>
      ) : null}
      {neighbours.length > 0 ? <Neighbours neighbours={neighbours} onOpen={onOpen} /> : null}
    </>
  );
}
