import "../theme/panel.css";
import "../theme/report.css";

import { type ReactNode, useEffect, useEffectEvent, useRef, useState } from "react";

import type { CampaignBoard } from "../api/board";
import type { Report, Written } from "../api/report";
import { useFollowWork } from "../board/backend";
import { fill, text } from "../text/en";
import { amount } from "../text/size";
import { counted, dayAndMonth, day } from "../text/when";
import { Button } from "../ui/Button";
import { LineWork } from "../ui/LineWork";
import { Stats } from "../ui/Stats";
import { Table } from "../ui/Table";
import { TopBar } from "../ui/TopBar";
import { Beside } from "./Beside";
import { Findings, Fixes } from "./Findings";
import { Outline, useOutline } from "./Outline";
import { type Editing, ReportParagraph } from "./ReportParagraph";
import { type Looking, Results } from "./Results";

const words = text.report;

function Part({ id, title, children }: { id: string; title: string; children: ReactNode }) {
  return (
    <section aria-labelledby={`part-${id}`}>
      <h3
        id={`part-${id}`}
        data-part={id}
        tabIndex={-1}
        className="mt-12 mb-3 title scroll-mt-5 text-2xl outline-none"
      >
        {title}
      </h3>
      {children}
    </section>
  );
}

function Empty({ report: { board, spokes }, onWrite }: { report: Report; onWrite: () => void }) {
  return (
    <main className="on-board grid flex-1 place-content-center justify-items-center gap-4 p-6 text-center">
      <LineWork spokes={spokes} look="size-50 opacity-45" />
      <h2 className="title text-2xl">{words.empty.title}</h2>
      <p className="max-w-120 text-lg text-on-board-muted">
        {fill(words.empty.what, {
          causes: counted(words.empty.causes, board.causes),
          fixes: counted(words.empty.fixes, board.fixes),
          runs: counted(words.empty.runs, board.runs),
        })}
      </p>
      <Button look="main" size="l" onClick={onWrite}>
        {words.empty.write}
      </Button>
      <p className="text-on-board-muted">{words.empty.noAi}</p>
    </main>
  );
}

function Before({ written, editing }: { written: Written; editing: Editing }) {
  const { compared, sentences } = written;
  if (!compared) return null;
  return (
    <>
      <h4 className="mt-8 mb-2 title text-xl">{words.compared.title}</h4>
      <Table
        label={words.compared.title}
        columns={[words.compared.what, ...compared.names]}
        rows={compared.rows.map(({ name, before, after }) => ({
          id: name,
          name,
          cells: [{ value: before }, { value: after, strong: true }],
        }))}
      />
      {compared.says ? <ReportParagraph sentence={sentences[compared.says]} {...editing} /> : null}
    </>
  );
}

type DocumentProps = {
  written: Written;
  spokes: readonly number[];
  looking: Looking;
  onLook: (looking: Looking) => void;
  editing: Editing;
};

function Document({ written, spokes, looking, onLook, editing }: DocumentProps) {
  const { title, from, to, runs, lead, stats, summary, how, sentences } = written;
  const paragraph = (id: string) => (
    <ReportParagraph key={id} sentence={sentences[id]} {...editing} />
  );
  return (
    <article className="relative mx-auto max-w-205 overflow-hidden rounded-l border border-border-control bg-surface-panel px-5 py-8 text-ink shadow-float lg:px-8 lg:py-12 xl:px-15.5">
      <LineWork
        spokes={spokes}
        look="absolute -top-25 -right-24 size-72 opacity-20 max-lg:hidden"
      />
      <h2
        data-part="summary"
        tabIndex={-1}
        className="relative max-w-140 title scroll-mt-20 text-3xl wrap-anywhere outline-none lg:text-4xl"
      >
        {title}
      </h2>
      <p className="mt-2 text-ink-muted">
        {fill(words.about, {
          tests: counted(words.tests, runs.length),
          from: dayAndMonth(from),
          to: day(to),
          version: words.version,
        })}
      </p>
      <div className="mt-6 mb-6">
        <ReportParagraph sentence={sentences[lead]} lead {...editing} />
      </div>
      <div className="mb-4 border-y border-border-soft py-4">
        <Stats stats={stats} />
      </div>
      {summary.map(paragraph)}
      <Part id="how" title={words.parts.how}>
        <div className="mb-3">{paragraph(how.says)}</div>
        <Table
          label={words.how.label}
          columns={[words.how.scenario, words.how.steps, words.how.share]}
          rows={how.scenarios.map(({ name, steps, share }) => ({
            id: name,
            name,
            cells: [{ value: amount(steps) }, { value: `${Math.round(share * 100)}%` }],
          }))}
        />
        {paragraph(how.limits)}
      </Part>
      <Part id="results" title={words.parts.results}>
        <Results written={written} looking={looking} onLook={onLook} editing={editing} />
        <Before written={written} editing={editing} />
      </Part>
      <Part id="findings" title={words.parts.findings}>
        <Findings written={written} editing={editing} />
      </Part>
      <Part id="fixes" title={words.parts.fixes}>
        <Fixes written={written} editing={editing} />
      </Part>
    </article>
  );
}

type Props = {
  campaign: CampaignBoard;
  report: Report;
  looking: Looking;
  onLook: (looking: Looking) => void;
  /** Writes it, or brings it up to date. */
  onWrite: () => void;
  /** Null goes back to what was written. */
  onEdit: (sentence: string, text: string | null) => void;
  onKeep: (sentence: string) => void;
  /** Shows a card on the board. */
  onOpen: (card: string) => void;
  /** The way back to the board. */
  end: ReactNode;
};

/** The report as its editor sees it, with the board behind every sentence. */
export function ReportPage(props: Props) {
  const { campaign, report, looking, onLook, onWrite, onEdit, onKeep, onOpen, end } = props;
  const { written, spokes, newRuns, changed } = report;
  useFollowWork(campaign.board.seq);
  const [sentence, setSentence] = useState<string | null>(null);
  const [card, setCard] = useState<string | null>(null);
  const heading = useRef<HTMLHeadingElement>(null);
  /** What the focus goes back to. */
  const from = useRef<HTMLElement | null>(null);
  const { scroller, at, onScroll, goTo } = useOutline();
  const isOld = newRuns.length > 0 || changed > 0;
  const toHeading = () => {
    heading.current?.focus();
  };
  const show = (next: string) => {
    if (document.activeElement instanceof HTMLElement) from.current = document.activeElement;
    setCard(next);
    toHeading();
  };
  const isWritten = written !== null;
  const wasWritten = useRef(isWritten);
  // The button that asked for it is gone.
  const onWritten = useEffectEvent(() => {
    if (isWritten && !wasWritten.current) goTo("summary");
    wasWritten.current = isWritten;
  });
  useEffect(() => {
    if (isWritten) onWritten();
  }, [isWritten]);
  const editing: Editing = {
    campaign,
    current: sentence,
    onEnter: (id) => {
      setSentence(id);
      setCard(null);
    },
    onEdit,
    onSource: show,
  };
  return (
    <div className="flex h-dvh flex-col bg-surface-board">
      <TopBar
        title={words.title}
        tab={fill(words.tab, { title: words.title })}
        end={
          <>
            {end}
            {written && isOld ? (
              <Button
                onClick={() => {
                  onWrite();
                  toHeading();
                }}
              >
                {words.update}
              </Button>
            ) : null}
          </>
        }
      >
        {null}
      </TopBar>
      {written ? (
        <div
          ref={scroller}
          onScrollCapture={onScroll}
          className="report-columns relative min-h-0 flex-1 max-lg:overflow-y-auto"
        >
          <Outline written={written} at={at} onGo={goTo} />
          <main
            data-scrolls
            className="relative scroll-smooth p-2 motion-reduce:scroll-auto lg:overflow-y-auto lg:px-5 lg:pt-6 lg:pb-20"
          >
            <Document
              written={written}
              spokes={spokes}
              looking={looking}
              onLook={onLook}
              editing={editing}
            />
          </main>
          <Beside
            campaign={campaign}
            report={report}
            card={card}
            sentence={sentence}
            heading={heading}
            onUpdate={() => {
              onWrite();
              toHeading();
            }}
            onKeep={(id) => {
              onKeep(id);
              toHeading();
            }}
            onUndo={(id) => {
              onEdit(id, null);
              toHeading();
            }}
            onSource={show}
            onOpen={onOpen}
            onClose={() => {
              const back = card ? from.current : null;
              if (card) setCard(null);
              else setSentence(null);
              if (back?.isConnected) back.focus();
              else toHeading();
            }}
          />
        </div>
      ) : (
        <Empty report={report} onWrite={onWrite} />
      )}
    </div>
  );
}
