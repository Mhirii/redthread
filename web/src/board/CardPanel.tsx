/* The opened card, beside the board. */
import { type FormEvent, useEffect, useEffectEvent, useRef, useState } from "react";

import type { CampaignBoard } from "../api/board";
import type { Op } from "../generated/board/Op";
import type { Verdict } from "../generated/board/Verdict";
import { type Opened, useBoardState } from "../state/board";
import { fill, text } from "../text/en";
import { Button } from "../ui/Button";
import { useConfirm } from "../ui/Confirm";
import { Icon } from "../ui/Icon";
import { InPlace } from "../ui/InPlace";
import { Notice } from "../ui/Notice";
import { Select } from "../ui/Select";
import { SidePanel } from "../ui/SidePanel";
import { Tabs } from "../ui/Tabs";
import { TextField } from "../ui/TextField";
import { useActions, useTalk } from "./backend";
import { type Detail, shownWith } from "./detail";
import { Facts, type FileEdit, PanelEvidence } from "./PanelEvidence";
import { PanelHistory, PanelTalk } from "./PanelTalk";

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
    <form ref={form} onSubmit={onSubmit} className="mt-3 grid gap-2">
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

function Decisions({ detail, onDecide }: { detail: Detail; onDecide: (verdict: Verdict) => void }) {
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
    <div ref={buttons} className="mt-3 flex flex-wrap gap-2">
      {decision === "decided" ? (
        <Button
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
  onCheck: () => void;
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
  const helps = reason === "changed" || reason === "unchecked";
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

function Shown({ detail, links }: { detail: Detail; links: ReturnType<typeof shownWith> }) {
  const { publish } = words;
  const { amount, title, body } = detail;
  return (
    <>
      <div className="mt-4 rounded-m border border-border-control bg-surface-card px-4 py-3 wrap-anywhere">
        <p className="text-lg font-semibold">{[amount, title].filter(Boolean).join(" ")}</p>
        {body ? <p className="mt-1 mb-3 text-ink-muted">{body}</p> : null}
        <Facts detail={detail} />
      </div>
      {links.length > 0 ? (
        <>
          <p className="mt-4">{publish.links}</p>
          <ul className="mt-1 list-disc pl-5">
            {links.map(({ link, card, thread }) => (
              <li key={link}>{fill(thread ? publish.thread : publish.link, { card })}</li>
            ))}
          </ul>
        </>
      ) : null}
      {detail.files.length > 0 ? <p className="mt-4 text-ink-muted">{publish.files}</p> : null}
    </>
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
  onOpen: (card: string) => void;
  onConnect: () => void;
  onFiles: (files: File[]) => void;
  edit: FileEdit;
  onEditProblem: (problem: string) => void;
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
  const { onFiles, edit: editFile, onEditProblem } = props;
  const { showTab, showFile } = useBoardState();
  const { change } = useActions();
  const { talk } = useTalk(detail.id);
  const { ask, dialog } = useConfirm();
  const [draft, setDraft] = useState("");
  const [askedForClient, setAskedForClient] = useState(false);
  const panel = useRef<HTMLElement>(null);
  /** What was pressed goes away once it is done. */
  const pressed = useRef(false);
  const { id, kind, level, title, body, suggested } = detail;
  const { saved } = words;
  const home = campaign.board.nodes[id]?.home;

  const focusFirst = () => {
    const decision = panel.current?.querySelector<HTMLElement>("[data-decision]");
    (decision ?? panel.current)?.focus({ preventScroll: true });
  };
  const onOpened = useEffectEvent(() => {
    if (opened.byKey) focusFirst();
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
            <Icon name={detail.byAi ? "robot" : "person"} />
            <span className="truncate">{detail.makers}</span>
          </span>
        </>
      }
      end={
        suggested ? null : (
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
            {detail.amount ? <p className="text-3xl">{detail.amount}</p> : null}
            {suggested ? (
              <p className="wrap-anywhere">{title}</p>
            ) : (
              <InPlace
                key={`${title}-title`}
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
          <div className="mt-1 -mx-1.5 max-h-50 overflow-y-auto px-1.5 text-lg text-ink-muted">
            {suggested ? (
              <p className="wrap-anywhere">{body}</p>
            ) : (
              <InPlace
                key={`${body}-text`}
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
          </div>
          <Unseen detail={detail} asked={askedForClient} onCheck={check} />
          {detail.checkAgain === null ? null : (
            <div className="mt-3">
              <Notice
                tone="look"
                title={text.board.adding.again.title}
                actions={
                  <Button
                    onClick={() => {
                      decide({ type: "confirmed" });
                    }}
                  >
                    {text.board.adding.again.still}
                  </Button>
                }
              >
                {fill(text.board.adding.again.why, { name: detail.checkAgain })}
              </Notice>
            </div>
          )}
          <Decisions detail={detail} onDecide={decide} />
        </div>
      }
    >
      <Tabs
        label={words.tabs}
        chosen={opened.tab}
        onChoose={showTab}
        tabs={[
          {
            value: "evidence",
            name: FIRST_TAB[kind] ?? words.tab.evidence,
            content: (
              <>
                <PanelEvidence
                  detail={detail}
                  shown={opened.file}
                  onShow={showFile}
                  onOpen={onOpen}
                  onConnect={onConnect}
                  onFiles={onFiles}
                  edit={{
                    // Both buttons go away once the file is checked.
                    onRight: (file) => {
                      pressed.current = true;
                      editFile.onRight(file);
                    },
                    onChange: (file) => {
                      pressed.current = true;
                      editFile.onChange(file);
                    },
                  }}
                />
                {home ? (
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
            value: "discussion",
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
              />
            ),
          },
          {
            value: "history",
            name: words.tab.history,
            content: <PanelHistory campaign={campaign} card={id} />,
          },
        ]}
      />
      {dialog}
    </SidePanel>
  );
}
