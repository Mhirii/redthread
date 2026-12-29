/* The opened card, beside the board. */
import { type FormEvent, type ReactNode, useEffect, useEffectEvent, useRef, useState } from "react";

import type { CampaignBoard, CurveChoice } from "../api/board";
import type { Op } from "../generated/board/Op";
import type { Verdict } from "../generated/board/Verdict";
import { type Opened, useBoardState } from "../state/board";
import { fill, text } from "../text/en";
import { LINES_FIRST } from "../theme/sizes";
import { Button } from "../ui/Button";
import { useConfirm } from "../ui/Confirm";
import { Icon } from "../ui/Icon";
import { InPlace } from "../ui/InPlace";
import { Notice } from "../ui/Notice";
import { Select } from "../ui/Select";
import { SidePanel } from "../ui/SidePanel";
import { Tabs } from "../ui/Tabs";
import { TextField } from "../ui/TextField";
import { toast } from "../ui/toast";
import { runOf, timeAround } from "./adding";
import { useActions, useBackend, useCurves, useElements, useTalk, type useWork } from "./backend";
import { type Detail, shownWith, titleOf } from "./detail";
import { doing, isWaiting, isWorking } from "./jobs";
import { notForACause } from "./links";
import { Answer, AskTheAi, Suggested } from "./PanelAsks";
import { type FileEdit, PanelEvidence, Without } from "./PanelEvidence";
import { PanelHistory, PanelTalk } from "./PanelTalk";
import { Shown } from "./Shown";

const words = text.board.panel;

const FIRST_TAB: Partial<Record<Detail["kind"], string>> = {
  symptom: words.tab.measurements,
  recommendation: words.tab.effect,
};

const nodeItem = (id: string) => ({ type: "node", id }) as const;

/** Asks for the reason, and doesn't take an empty one. */
function RuleOut({ onSave, onCancel }: { onSave: (reason: string) => void; onCancel: () => void }) {
  const [reason, setReason] = useState("");
  const [missing, setMissing] = useState(false);
  const form = useRef<HTMLFormElement>(null);
  useEffect(() => {
    form.current?.querySelector("input")?.focus();
  }, []);
  const onSubmit = (event: FormEvent) => {
    event.preventDefault();
    if (reason.trim()) onSave(reason.trim());
    else {
      setMissing(true);
      form.current?.querySelector("input")?.focus();
    }
  };
  return (
    <form ref={form} onSubmit={onSubmit} className="grid basis-full gap-2">
      <TextField
        label={words.reason.label}
        hint={words.reason.hint}
        error={missing && !reason.trim() ? words.reason.missing : null}
        value={reason}
        onChange={(event) => {
          setReason(event.target.value);
        }}
        onKeyDown={(event) => {
          if (event.key !== "Escape") return;
          event.preventDefault();
          onCancel();
        }}
      />
      <div className="flex gap-2">
        <Button type="submit">{words.reason.save}</Button>
        <Button look="quiet" onClick={onCancel}>
          {words.reason.cancel}
        </Button>
      </div>
    </form>
  );
}

/** Three lines of it, until someone asks for more or writes in it. */
function LongText({ text: written, children }: { text: string; children: ReactNode }) {
  const [open, setOpen] = useState(false);
  const [isLong, setIsLong] = useState(false);
  const box = useRef<HTMLDivElement>(null);
  useEffect(() => {
    const element = box.current;
    if (!element) return undefined;
    const measure = () => {
      const line = Number.parseFloat(getComputedStyle(element).lineHeight);
      setIsLong(element.scrollHeight > LINES_FIRST * line + 1);
    };
    measure();
    const observer = new ResizeObserver(measure);
    observer.observe(element);
    return () => {
      observer.disconnect();
    };
    // oxlint-disable-next-line react/exhaustive-effect-dependencies -- another text can be longer
  }, [written]);
  return (
    <>
      <div
        ref={box}
        data-open={open || undefined}
        onFocus={() => {
          setOpen(true);
        }}
        className="panel-text mt-1 -mx-1.5 px-1.5 text-lg text-ink-muted"
      >
        {children}
      </div>
      {isLong ? (
        <Button
          size="s"
          look="quiet"
          aria-expanded={open}
          onClick={() => {
            // Nobody could scroll it back once it is closed.
            if (open) box.current?.scrollTo(0, 0);
            setOpen(!open);
          }}
        >
          {open ? words.showLess : words.showAll}
        </Button>
      ) : null}
    </>
  );
}

type DecisionsProps = {
  detail: Detail;
  onDecide: (verdict: Verdict) => void;
  onCause: () => void;
};

function Decisions({ detail, onDecide, onCause }: DecisionsProps) {
  const [asking, setAsking] = useState(false);
  const buttons = useRef<HTMLDivElement>(null);
  const cancelled = useRef(false);
  useEffect(() => {
    if (asking || !cancelled.current) return;
    cancelled.current = false;
    buttons.current?.querySelector<HTMLElement>("[data-rule-out]")?.focus();
  }, [asking]);
  const { kind, decision } = detail;
  if (!decision) return null;
  if (asking && decision === "open") {
    return (
      <RuleOut
        onSave={(reason) => {
          setAsking(false);
          onDecide({ type: "ruled_out", reason });
        }}
        onCancel={() => {
          cancelled.current = true;
          setAsking(false);
        }}
      />
    );
  }
  const isCause = kind === "root_cause";
  return (
    <div ref={buttons} className="contents">
      {decision === "decided" ? (
        <Button
          look="quiet"
          data-decision=""
          onClick={() => {
            onDecide({ type: "open" });
          }}
        >
          {words.reopen}
        </Button>
      ) : (
        <Button
          look={isCause ? "danger" : "main"}
          data-decision=""
          onClick={() => {
            onDecide({ type: "confirmed" });
          }}
        >
          {words.confirm}
        </Button>
      )}
      {decision === "open" && !isCause ? (
        <Button
          data-rule-out=""
          onClick={() => {
            setAsking(true);
          }}
        >
          {words.ruleOut}
        </Button>
      ) : null}
      {isCause || detail.ruledOut ? null : (
        <Button look="danger" onClick={onCause}>
          {words.isCause}
        </Button>
      )}
    </div>
  );
}

/** Why the client can't see it, or sees something older, and what helps. */
function Unseen({
  detail,
  asked,
  onCheck,
}: {
  detail: Detail;
  asked: boolean;
  /** Null on a board that can't be changed. */
  onCheck: (() => void) | null;
}) {
  const { check } = words;
  const { outdated } = detail;
  const blocked = asked && detail.level !== "public" ? detail.blocked : null;
  const lines = {
    changed: [check.changed, check.changedWhy],
    reopened: [check.reopened, check.reopenedWhy],
    unchecked: [check.checkFirst, check.checkFirstWhy],
    unconfirmed: [check.confirmFirst, check.confirmFirstWhy],
  } as const;
  const reason = outdated ?? blocked;
  if (!reason) return null;
  const [title, why] = lines[reason];
  const helps = onCheck && (reason === "changed" || reason === "unchecked");
  return (
    <div className="mt-3">
      <Notice
        tone="look"
        title={title}
        actions={helps ? <Button onClick={onCheck}>{check.done}</Button> : null}
      >
        {why}
      </Notice>
    </div>
  );
}

type PartOfProps = {
  campaign: CampaignBoard;
  problem: string;
  onMove: (problem: string, name: string) => void;
  onEdit: (problem: string) => void;
};

/** The same as dragging it there, for the keyboard. */
function PartOf({ campaign, problem, onMove, onEdit }: PartOfProps) {
  const { problem: lines } = text.board;
  const all = Object.values(campaign.board.problems).flatMap((one) =>
    one ? [{ value: one.id, name: one.name.text }] : [],
  );
  return (
    <div className="mb-6 flex items-end gap-2">
      <div className="min-w-0 flex-1">
        <Select
          field
          label={lines.part}
          chosen={problem}
          onChoose={(next) => {
            onMove(next, all.find(({ value }) => value === next)?.name ?? "");
          }}
          options={all}
        />
      </div>
      <Button
        onClick={() => {
          onEdit(problem);
        }}
      >
        {lines.change}
      </Button>
    </div>
  );
}

type Props = {
  campaign: CampaignBoard;
  detail: Detail;
  opened: Opened;
  /** What the AI does, and how to ask it. */
  ai: ReturnType<typeof useWork>;
  onOpen: (card: string) => void;
  onConnect: () => void;
  onFiles: (files: File[]) => void;
  onCurve: (curve: CurveChoice, run: string) => void;
  edit: FileEdit;
  onEditProblem: (problem: string) => void;
  /** On the suggestion that this card is. */
  onDecide: (proposal: string, accepted: boolean) => void;
  onClose: () => void;
};

export function CardPanel({
  campaign,
  detail,
  opened,
  onOpen,
  onConnect,
  onClose,
  ...props
}: Props) {
  const { ai, onFiles, onCurve, edit: editFile, onEditProblem, onDecide } = props;
  const { showTab, showFile } = useBoardState();
  const { change } = useActions();
  const { parts } = useBackend();
  const { talk } = useTalk(detail.id);
  const run = runOf(campaign, detail.id);
  const elements = useElements(campaign, detail.id);
  const { data: curves } = useCurves(run, timeAround(campaign, detail.id, detail.moment));
  const { work, ask: askAi, stop } = ai;
  const { ask, dialog } = useConfirm();
  const [draft, setDraft] = useState("");
  const [askedForClient, setAskedForClient] = useState(false);
  const panel = useRef<HTMLElement>(null);
  /** What was pressed goes away once it is done. */
  const pressed = useRef(false);
  const { id, kind, level, title, body, suggested, proposal } = detail;
  /** Its words can't be changed here. */
  const fixed = suggested || !parts.change;
  const { saved } = words;
  const home = campaign.board.nodes[id]?.home;

  const focusFirst = () => {
    const decision = panel.current?.querySelector<HTMLElement>("[data-decision]");
    (decision ?? panel.current)?.focus({ preventScroll: true });
  };
  const goToPart = (part: string, row: string | null) => {
    const start = panel.current?.querySelector<HTMLElement>(`[data-part="${part}"]`);
    const found =
      row && start?.parentElement?.querySelector<HTMLElement>(`[data-row="${CSS.escape(row)}"]`);
    // A row takes no focus otherwise.
    if (found) found.tabIndex = -1;
    const heading = found || start;
    heading?.focus({ preventScroll: true });
    // Only its tab. `scrollIntoView` would move the board along.
    const list = heading?.closest('[role="tabpanel"]');
    if (heading && list) {
      list.scrollTop += heading.getBoundingClientRect().top - list.getBoundingClientRect().top;
    }
  };
  const onOpened = useEffectEvent(() => {
    const { at, row } = opened;
    // Once its tab is there.
    if (at) requestAnimationFrame(() => goToPart(at, row));
    else if (opened.byKey) focusFirst();
  });
  useEffect(() => {
    onOpened();
    // oxlint-disable-next-line react/exhaustive-effect-dependencies -- also when it was open already
  }, [opened.time]);
  const onPressed = useEffectEvent(focusFirst);
  useEffect(() => {
    if (!pressed.current || document.activeElement !== document.body) return;
    pressed.current = false;
    onPressed();
  });

  const item = nodeItem(id);
  const jobs = work?.jobs.filter((job) => job.request.target?.id === id && isWaiting(job)) ?? [];
  const recheck = jobs.find(({ request }) => request.kind === "reverify") ?? null;
  const questions = jobs.filter(({ request }) => request.kind === "ask");
  const reading = questions.find(isWorking);
  const connected = work?.connected ?? false;
  const { ai: aiWords } = text.board;
  const startTalk = () => {
    showTab("discussion");
    // Once its tab is there.
    requestAnimationFrame(() => {
      panel.current?.querySelector<HTMLElement>("[data-talk] textarea")?.focus();
    });
  };
  const act = (ops: Op[], message: string, canUndo = true) => {
    pressed.current = true;
    setAskedForClient(false);
    void change(ops, message, canUndo);
  };
  const check = () => {
    act([{ type: "verify", item }], saved.checked, level !== "public");
  };
  const decide = (verdict: Verdict) => {
    const isCause = kind === "root_cause";
    const confirmed = verdict.type === "confirmed";
    const op: Op = isCause
      ? { type: "set_cause", id, confirmed }
      : { type: "set_hypothesis", id, verdict };
    const said = {
      confirmed: isCause ? saved.rootCause : saved.confirmed,
      ruled_out: saved.ruledOut,
      open: saved.reopened,
    };
    // Whoever confirms it has also read it.
    act(
      confirmed ? [op, { type: "verify", item }] : [op],
      said[verdict.type],
      !(confirmed && level === "public"),
    );
  };

  /** In one step, so that one undo takes back all of it. */
  const makeCause = () => {
    const other = notForACause(campaign.board, campaign.me, id);
    if (other) {
      toast({ message: fill(words.causeLinked, { card: titleOf(campaign, other) }) });
      return;
    }
    act(
      [
        { type: "set_role", id, role: "root_cause" },
        { type: "set_cause", id, confirmed: true },
        { type: "verify", item },
      ],
      saved.rootCause,
      level !== "public",
    );
  };

  const publish = () => {
    const links = shownWith(campaign, id);
    const by = panel.current?.querySelector<HTMLElement>("[data-level] button");
    if (!by) return;
    const { publish: lines } = words;
    ask(
      by,
      {
        title: lines.title,
        consequence: lines.consequence,
        details: <Shown detail={detail} links={links} />,
        keep: lines.keep,
        confirm: lines.confirm,
      },
      () => {
        const added = links.filter(({ known }) => !known);
        const items = [item, ...added.map(({ link }) => ({ type: "link", id: link }) as const)];
        act(
          items.map((one) => ({ type: "publish", item: one })),
          saved.public,
          false,
        );
      },
    );
  };
  const setLevel = (next: Detail["level"]) => {
    if (next === "public") {
      if (detail.blocked) setAskedForClient(true);
      else publish();
      return;
    }
    const was = level === "public" ? saved.wasPublic : saved[next];
    act([{ type: "set_level", item, level: next }], was, level !== "public");
  };

  const { level: levels } = words;
  const blockedWhy =
    detail.blocked === "unconfirmed"
      ? words.check.confirmFirst
      : detail.blocked
        ? words.check.checkFirst
        : levels.clientHint;
  const edit = (what: { title: string } | { body: string }, message: string) => {
    void change([{ type: "edit_node", id, title: null, body: null, ...what }], message);
  };
  return (
    <SidePanel
      ref={panel}
      close={words.close}
      onClose={onClose}
      top={
        <>
          <span data-kind-colour={kind} className="kind-ink flex items-center gap-1.5 font-medium">
            <Icon name={kind} />
            {text.board.kinds[kind]}
          </span>
          <span className="flex min-w-0 items-center gap-1">
            <Icon name={detail.byRobot ? "robot" : "person"} />
            <span className="truncate">{detail.makers}</span>
          </span>
        </>
      }
      end={
        fixed ? null : (
          <span data-level="">
            <Select
              label={levels.label}
              chosen={level}
              onChoose={setLevel}
              options={[
                {
                  value: "private",
                  name: levels.private,
                  hint: detail.mine ? levels.privateHint : levels.notYours,
                  disabled: !detail.mine,
                },
                { value: "internal", name: levels.internal, hint: levels.internalHint },
                { value: "public", name: levels.client, hint: blockedWhy },
              ]}
            />
          </span>
        )
      }
      title={[detail.amount, title || body].filter(Boolean).join(" ")}
      head={
        <div className="pb-3">
          <div className="title mt-1 text-2xl">
            {detail.amount ? (
              <div className="flex flex-wrap items-center gap-x-3">
                <p data-kind-colour={kind} className="kind-ink text-4xl">
                  {detail.amount}
                </p>
                <div>
                  {detail.bars?.limit ? <Without>{detail.bars.limit}</Without> : null}
                  {detail.without ? <Without>{detail.without}</Without> : null}
                </div>
              </div>
            ) : null}
            {fixed ? (
              <p className="wrap-anywhere">{title}</p>
            ) : (
              <InPlace
                label={words.title}
                value={title}
                placeholder={words.noTitle}
                onSave={(next) => {
                  edit({ title: next }, saved.title);
                }}
                onDone={focusFirst}
              />
            )}
          </div>
          <LongText text={body}>
            {fixed ? (
              <p className="wrap-anywhere">{body}</p>
            ) : (
              <InPlace
                lines
                label={words.text}
                value={body}
                placeholder={words.noText}
                onSave={(next) => {
                  edit({ body: next }, saved.text);
                }}
                onDone={focusFirst}
              />
            )}
          </LongText>
          <Unseen detail={detail} asked={askedForClient} onCheck={parts.change ? check : null} />
          {detail.checkAgain === null ? null : (
            <div className="mt-3">
              <Notice
                tone="look"
                title={text.board.adding.again.title}
                actions={
                  parts.change ? (
                    <Button
                      onClick={() => {
                        decide({ type: "confirmed" });
                      }}
                    >
                      {text.board.adding.again.still}
                    </Button>
                  ) : null
                }
              >
                {fill(text.board.adding.again.why, { name: detail.checkAgain })}
              </Notice>
            </div>
          )}
          {detail.atOnce.length > 0 ? (
            <div className="mt-3">
              <Notice
                tone="look"
                title={words.atOnce.title}
                actions={detail.atOnce.map((one) => (
                  <Button
                    key={one.id}
                    onClick={() => {
                      onOpen(one.id);
                    }}
                  >
                    {one.name}
                  </Button>
                ))}
              >
                {words.atOnce.why}
              </Notice>
            </div>
          ) : null}
          {kind === "open_question" && !fixed ? (
            <Answer
              answer={detail.answer}
              onSave={(answer) => {
                act([{ type: "answer_question", id, text: answer }], words.question.saved);
              }}
            />
          ) : null}
          <div className="mt-3 flex flex-wrap items-center gap-2 empty:hidden">
            {proposal && parts.change ? (
              <Suggested
                stale={detail.stale}
                onDecide={(accepted) => {
                  pressed.current = true;
                  onDecide(proposal, accepted);
                }}
              />
            ) : null}
            {parts.change ? (
              <Decisions detail={detail} onDecide={decide} onCause={makeCause} />
            ) : null}
            {suggested || kind === "note" || !parts.ai ? null : (
              <AskTheAi
                job={recheck}
                onRecheck={() => {
                  void askAi(
                    { kind: "reverify", prompt: "", card: id },
                    connected ? aiWords.rechecking : aiWords.waits,
                  );
                }}
                onAsk={startTalk}
                onStop={(job) => {
                  void stop(job.request.id, aiWords.stopped);
                }}
                command={fill(text.claudeCode.card, {
                  card: id,
                  campaign: campaign.runs[0]?.campaign ?? campaign.project.name,
                })}
              />
            )}
          </div>
        </div>
      }
    >
      <Tabs
        label={words.tabs}
        chosen={opened.tab}
        onChoose={showTab}
        tabs={[
          {
            value: "evidence" as const,
            name: FIRST_TAB[kind] ?? words.tab.evidence,
            content: (
              <>
                <PanelEvidence
                  detail={detail}
                  shown={opened.file}
                  elements={elements}
                  whole={opened.at === "failed" ? opened.time : null}
                  onShow={showFile}
                  onOpen={onOpen}
                  onConnect={parts.change ? onConnect : null}
                  onFiles={parts.files ? onFiles : null}
                  curves={curves ?? []}
                  onCurve={(curve) => {
                    if (run) onCurve(curve, run);
                  }}
                  edit={
                    parts.change && parts.files
                      ? {
                          // Both buttons go away once the file is checked.
                          onRight: (file) => {
                            pressed.current = true;
                            editFile.onRight(file);
                          },
                          onChange: (file) => {
                            pressed.current = true;
                            editFile.onChange(file);
                          },
                        }
                      : null
                  }
                />
                {home && parts.change ? (
                  <PartOf
                    campaign={campaign}
                    problem={home.problem}
                    onMove={(problem, name) => {
                      void change(
                        [{ type: "move_node", id, home: { problem, place: null } }],
                        fill(text.board.problem.moved, { name }),
                      );
                    }}
                    onEdit={onEditProblem}
                  />
                ) : null}
              </>
            ),
          },
          {
            value: "discussion" as const,
            name: words.tab.discussion,
            count: talk.data?.length ?? 0,
            content: (
              <PanelTalk
                campaign={campaign}
                card={id}
                files={detail.files}
                onShow={showFile}
                typed={draft}
                onType={setDraft}
                reading={reading ? doing(reading) : null}
                waits={!reading && questions.length > 0}
                onAsk={
                  suggested || !parts.ai
                    ? null
                    : (prompt) =>
                        askAi(
                          { kind: "ask", prompt, card: id },
                          connected ? aiWords.asked : aiWords.waits,
                        )
                }
              />
            ),
          },
          {
            value: "history" as const,
            name: words.tab.history,
            content: <PanelHistory campaign={campaign} card={id} />,
          },
        ].filter(
          ({ value }) => value === "evidence" || parts[value === "history" ? value : "talk"],
        )}
      />
      {dialog}
    </SidePanel>
  );
}
