import "../theme/panel.css";
import "../theme/report.css";

import { type ReactNode, useEffect, useEffectEvent, useRef, useState } from "react";

import type { CampaignBoard } from "../api/board";
import { useActions, useFollowWork } from "../board/backend";
import { WhyNot } from "../board/WhyNot";
import type { Choosable, ForClient, Report, Version, Written } from "../api/report";
import type { Op } from "../generated/board/Op";
import { fill, text } from "../text/en";
import { amount } from "../text/size";
import { counted, dayAndMonth, day } from "../text/when";
import { Button } from "../ui/Button";
import { Choice } from "../ui/Choice";
import { useConfirm } from "../ui/Confirm";
import { LineWork } from "../ui/LineWork";
import { PageBar } from "../ui/PageBar";
import { Stats } from "../ui/Stats";
import { Table } from "../ui/Table";
import { TopBar } from "../ui/TopBar";
import { Beside, Unconnected } from "./Beside";
import { Findings, Fixes } from "./Findings";
import { forClient } from "./clientSees";
import { HiddenLines } from "./HiddenLine";
import { MeasuredTable } from "./MeasuredTable";
import { Outline, Standing, useOutline } from "./Outline";
import { type Editing, ReportParagraph } from "./ReportParagraph";
import { comparedTitle } from "./exported";
import { type Looking, Results } from "./Results";
import { RunStrip } from "./RunStrip";
import { useAppearing } from "./useAppearing";
import { hiding, showing } from "./showing";
import { ShowMany } from "./ShowMany";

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

function Empty({ report, onWrite }: { report: Report; onWrite: () => void }) {
  const { board, spokes, unconnected } = report;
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
      <Unconnected count={unconnected} look="max-w-120 text-on-board" />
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
      <h4 className="mt-8 mb-2 title text-xl">{comparedTitle(compared)}</h4>
      <Table
        label={comparedTitle(compared)}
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
  client: ForClient | null;
  spokes: readonly number[];
  looking: Looking;
  onLook: (looking: Looking) => void;
  editing: Editing;
  /** The parts come one after the other. */
  appears: boolean;
};

function Document({ written, client, spokes, looking, onLook, editing, appears }: DocumentProps) {
  const { title, from, to, runs, lead, stats, summary, how, sentences } = written;
  const which = client ? words.client.version : words.version;
  const paragraph = (id: string) => (
    <ReportParagraph key={id} sentence={sentences[id]} {...editing} />
  );
  return (
    <article
      data-appears={appears || undefined}
      className="report-page relative mx-auto max-w-205 overflow-hidden rounded-l border border-border-control bg-surface-panel px-5 py-8 text-ink shadow-float lg:px-8 lg:py-12 xl:px-15.5"
    >
      <LineWork
        spokes={spokes}
        look="absolute -top-25 -right-24 size-72 opacity-20 max-lg:hidden"
      />
      <h2
        data-part="summary"
        tabIndex={-1}
        className="relative max-w-140 scroll-mt-20 font-semibold wrap-anywhere outline-none"
      >
        {title}
      </h2>
      <p className="text-ink-muted">
        {from === null || to === null
          ? which
          : fill(day(from) === day(to) ? words.aboutDay : words.about, {
              tests: counted(words.tests, runs.length),
              from: dayAndMonth(from),
              to: day(to),
              version: which,
            })}
      </p>
      <div className="mt-3 mb-5">
        <ReportParagraph sentence={sentences[lead]} lead {...editing} />
      </div>
      {runs.length > 0 ? <RunStrip runs={runs} /> : null}
      {stats.length > 0 ? (
        <div className="mb-4 border-b border-border-soft py-4">
          <Stats stats={stats} />
        </div>
      ) : null}
      {summary.map(paragraph)}
      <HiddenLines client={client} at="summary" />
      <Part id="how" title={words.parts.how}>
        <div className="mb-3">{how.says.map(paragraph)}</div>
        {how.scenarios.length > 0 ? (
          <Table
            label={words.how.label}
            columns={[words.how.scenario, words.how.steps, words.how.share]}
            rows={how.scenarios.map(({ name, steps, share }) => ({
              id: name,
              name,
              cells: [{ value: amount(steps) }, { value: `${Math.round(share * 100)}%` }],
            }))}
          />
        ) : null}
        {how.tables.map((table, index) => (
          // oxlint-disable-next-line react/no-array-index-key -- the server gives a table no name
          <MeasuredTable key={index} label={words.how.label} table={table} />
        ))}
        {how.limits.map(paragraph)}
      </Part>
      <Part id="results" title={words.parts.results}>
        <Results written={written} looking={looking} onLook={onLook} editing={editing} />
        <Before written={written} editing={editing} />
      </Part>
      <Part id="findings" title={words.parts.findings}>
        <Findings written={written} client={client} editing={editing} />
      </Part>
      <Part id="fixes" title={words.parts.fixes}>
        <Fixes written={written} client={client} editing={editing} />
      </Part>
    </article>
  );
}

type Props = {
  campaign: CampaignBoard;
  report: Report;
  version: Version;
  /** Null while there is only one. */
  onVersion: ((version: Version) => void) | null;
  /** What the client may see has changed. */
  onShown: () => void;
  onNameGap: (named: boolean) => void;
  looking: Looking;
  onLook: (looking: Looking) => void;
  /** Writes it, or brings it up to date. */
  onWrite: () => void;
  /** Null goes back to what was written. */
  onEdit: (sentence: string, text: string | null) => void;
  onKeep: (sentence: string) => void;
  /** Shows a card on the board. */
  onOpen: (card: string) => void;
  /** The campaign, for the bar of every page. None on the demo. */
  way?: { id: string; name: string | undefined };
  /** The demo's way back to the board. */
  end?: ReactNode;
  /** The way on, once it is written. */
  next: ReactNode;
};

const { level, saved } = text.board.panel;
const isVersion = (value: string): value is Version => value === "internal" || value === "client";

/** The report as its editor sees it, with the board behind every sentence. */
export function ReportPage(props: Props) {
  const { campaign, report, looking, onLook, onWrite, onEdit, onKeep, onOpen, end, next } = props;
  const { version, onVersion, onShown, onNameGap, way } = props;
  const { written, spokes, newRuns, changed } = report;
  useFollowWork(campaign.board.seq);
  const [sentence, setSentence] = useState<string | null>(null);
  const [card, setCard] = useState<string | null>(null);
  const [explaining, setExplaining] = useState<string | null>(null);
  /** All that the report leaves out is shown beside it. */
  const [isMore, setMore] = useState(false);
  const heading = useRef<HTMLHeadingElement>(null);
  const standing = useRef<HTMLElement>(null);
  /** What the focus goes back to. */
  const from = useRef<HTMLElement | null>(null);
  const { scroller, at, onScroll, goTo } = useOutline();
  const { change, decide } = useActions();
  const { ask, dialog } = useConfirm();
  const isOld = newRuns.length > 0 || changed > 0;
  const toHeading = () => {
    // Once it is there, or gone.
    requestAnimationFrame(() => {
      const isShown = heading.current?.checkVisibility();
      (isShown ? heading.current : standing.current)?.focus();
    });
  };
  const show = (id: string) => {
    if (document.activeElement instanceof HTMLElement) from.current = document.activeElement;
    setCard(id);
    toHeading();
  };
  const isWritten = written !== null;
  const { appears, appear } = useAppearing();
  /** Someone pressed "Write it" here. One that was written before is simply there. */
  const asked = useRef(false);
  // The button that asked for it is gone.
  const onWritten = useEffectEvent(() => {
    if (!asked.current) return;
    asked.current = false;
    goTo("summary");
    appear();
  });
  useEffect(() => {
    if (isWritten) onWritten();
  }, [isWritten]);
  const act = async (ops: readonly Op[], message: string, canUndo = false) => {
    if (await change(ops, message, canUndo)) onShown();
  };
  const onClient = {
    onShow: (choices: readonly Choosable[], by: HTMLElement) => {
      const { ops, details } = showing(campaign, choices, report.client?.unsaid ?? []);
      const { publish } = text.board.panel;
      const [first] = choices;
      const isOne = choices.length === 1;
      const title = isOne
        ? publish.title
        : fill(words.client.showAll, { count: String(choices.length) });
      const message =
        isOne && first ? saved.public : fill(words.client.shown, { count: String(choices.length) });
      ask(
        by,
        {
          title,
          consequence: publish.consequence,
          details,
          keep: publish.keep,
          confirm: publish.confirm,
        },
        () => void act(ops, message),
        // The button for all of them goes away.
        isOne ? by : heading.current,
      );
    },
    onHide: (choice: Choosable) => {
      void act(hiding(report.client?.choices ?? [], choice), saved.wasPublic);
    },
    onCheck: async ({ card: id }: Choosable) =>
      act([{ type: "verify", item: { type: "node", id } }], saved.checked, true),
    onAnswer: (proposal: string, yes: boolean, id: string, by: HTMLElement) => {
      const answer = async (more: readonly Op[]) => {
        const said = yes ? saved.public : text.board.review.denied;
        const onWhy = () => {
          setExplaining(proposal);
        };
        if (!(await decide([proposal], yes, said, !yes, yes ? undefined : onWhy))) return;
        // The way to it comes along, as when someone ticks it.
        if (more.length > 0) await change(more, said, false);
        onShown();
        toHeading();
      };
      const choice = report.client?.choices.find((one) => one.card === id);
      if (!yes || !choice) {
        void answer([]);
        return;
      }
      const { ops, details } = showing(campaign, [choice], report.client?.unsaid ?? []);
      const more = ops.filter(({ item }) => item.id !== id);
      const { title, consequence, keep, confirm } = text.board.panel.publish;
      const question = { title, consequence, keep, confirm, details };
      ask(by, question, () => void answer(more), heading.current);
    },
    onNameGap: (named: boolean) => {
      onNameGap(named);
      toHeading();
    },
    onGoTo: (id: string) => {
      const found = scroller.current?.querySelector(`[data-sentence="${CSS.escape(id)}"]`);
      found?.scrollIntoView({ block: "center" });
      found?.querySelector<HTMLElement>("[contenteditable]")?.focus({ preventScroll: true });
    },
  };
  const editing: Editing = {
    campaign: version === "client" ? forClient(campaign) : campaign,
    current: sentence,
    sources: version === "internal",
    onEnter: (id) => {
      setSentence(id);
      setCard(null);
    },
    onLeave: () => {
      setSentence(null);
      toHeading();
    },
    onEdit,
    onSource: show,
  };
  // The way back from a version that nobody has written yet.
  const versions =
    onVersion && (written || version === "client") ? (
      <Choice
        label={words.client.which}
        options={[
          { value: "internal", name: level.internal },
          { value: "client", name: level.client },
        ]}
        chosen={version}
        onChoose={(value) => {
          asked.current = false;
          setMore(false);
          setSentence(null);
          setCard(null);
          if (isVersion(value)) onVersion(value);
        }}
      />
    ) : null;
  const tools = (
    <>
      {end}
      {version === "client" && report.client?.onBoard ? <ShowMany campaign={campaign} /> : null}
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
      {written ? next : null}
    </>
  );
  const tab = fill(words.tab, { title: words.title });
  return (
    <div className="flex h-dvh flex-col bg-surface-board">
      {way ? (
        <PageBar
          project={campaign.project}
          campaign={way}
          name={words.title}
          tab={tab}
          here="report"
          canReport
          end={
            <>
              {versions}
              {tools}
            </>
          }
        />
      ) : (
        <TopBar title={words.title} tab={tab} end={tools}>
          {versions}
        </TopBar>
      )}
      {written ? (
        <div
          ref={scroller}
          onScrollCapture={onScroll}
          className="report-columns relative min-h-0 flex-1 max-lg:overflow-y-auto"
        >
          <Outline written={written} at={at} onGo={goTo}>
            {report.client ? null : (
              <Standing
                report={report}
                place={standing}
                onUpdate={() => {
                  onWrite();
                  toHeading();
                }}
                onMore={() => {
                  if (document.activeElement instanceof HTMLElement) {
                    from.current = document.activeElement;
                  }
                  setSentence(null);
                  setCard(null);
                  setMore(true);
                  toHeading();
                }}
              />
            )}
          </Outline>
          <main
            data-scrolls
            className="relative scroll-smooth p-2 still:scroll-auto lg:overflow-y-auto lg:px-5 lg:pt-6 lg:pb-20"
          >
            <Document
              key={version}
              written={written}
              client={report.client}
              spokes={spokes}
              looking={looking}
              onLook={onLook}
              editing={editing}
              appears={appears}
            />
          </main>
          <Beside
            campaign={campaign}
            report={report}
            card={card}
            sentence={sentence}
            heading={heading}
            open={isMore}
            onClient={onClient}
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
              const back = card || (isMore && !sentence) ? from.current : null;
              if (card) setCard(null);
              else if (sentence) setSentence(null);
              else setMore(false);
              if (back?.isConnected) back.focus();
              else toHeading();
            }}
          />
        </div>
      ) : (
        <Empty
          report={report}
          onWrite={() => {
            asked.current = true;
            onWrite();
          }}
        />
      )}
      {dialog}
      {explaining ? (
        <WhyNot
          proposal={explaining}
          onSave={(op, message) => {
            setExplaining(null);
            void change([op], message);
          }}
          onClose={() => {
            setExplaining(null);
          }}
          onClosed={() => {
            toHeading();
            return true;
          }}
        />
      ) : null}
    </div>
  );
}
