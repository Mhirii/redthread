/* The discussion of a card, and what happened to it. */
import {
  type Dispatch,
  type FormEvent,
  Fragment,
  type SetStateAction,
  useRef,
  useState,
} from "react";

import type { CampaignBoard } from "../api/board";
import type { Message as Said } from "../generated/board/Message";
import { fill, LOCALE, text } from "../text/en";
import { Button } from "../ui/Button";
import { Icon } from "../ui/Icon";
import { Message } from "../ui/Message";
import { ErrorNotice } from "../ui/Notice";
import { Busy } from "../ui/Progress";
import { Source } from "../ui/Source";
import { TextField } from "../ui/TextField";
import { useHistory, useTalk } from "./backend";
import { type FileLook, nameOf } from "./detail";
import { eventsOf } from "./history";
import { useNumeral } from "./numeral";

const words = text.board.panel;

const when = new Intl.DateTimeFormat(LOCALE, {
  weekday: "long",
  day: "numeric",
  month: "short",
  hour: "2-digit",
  minute: "2-digit",
  hourCycle: "h23",
});

const POINTS_AT = /\[(\d+)\]/;

type BodyProps = { body: string; files: readonly FileLook[]; onShow: (file: string) => void };

/** "[8]" points at the eighth file of the card. */
function Body({ body, files, onShow }: BodyProps) {
  const numeral = useNumeral();
  return body.split(POINTS_AT).map((part, index) => {
    // Every second part is what stood in the brackets.
    const file = index % 2 === 1 ? files[Number(part) - 1] : undefined;
    if (!file) {
      // oxlint-disable-next-line react/no-array-index-key -- the text never changes
      return <Fragment key={index}>{index % 2 === 1 ? `[${part}]` : part}</Fragment>;
    }
    return (
      <Source
        // oxlint-disable-next-line react/no-array-index-key -- the text never changes
        key={index}
        number={numeral(Number(part))}
        name={fill(words.discussion.source, { number: numeral(Number(part)), name: file.title })}
        onOpen={() => {
          onShow(file.id);
        }}
      />
    );
  });
}

type TalkProps = {
  campaign: CampaignBoard;
  card: string;
  files: readonly FileLook[];
  onShow: (file: string) => void;
  /** Kept by the panel, so that another tab doesn't lose it. */
  typed: string;
  onType: Dispatch<SetStateAction<string>>;
  /** Null for a suggestion, which has to be decided on first. */
  onAsk: ((question: string) => Promise<boolean>) | null;
  /** What the AI reads for an answer right now. */
  reading: string | null;
  /** A question is in line until an AI connects. */
  waits: boolean;
};

export function PanelTalk({ campaign, card, files, onShow, typed, onType, ...props }: TalkProps) {
  const { onAsk, reading, waits } = props;
  const { talk, say } = useTalk(card);
  const [sending, setSending] = useState(false);
  const [missing, setMissing] = useState(false);
  const form = useRef<HTMLFormElement>(null);
  const [failed, setFailed] = useState<Error | null>(null);
  const send = async (toAi: boolean) => {
    const body = typed.trim();
    if (sending) return;
    setMissing(!body && toAi);
    if (!body) {
      if (toAi) form.current?.querySelector("textarea")?.focus();
      return;
    }
    // It says itself what went wrong.
    const post = toAi && onAsk ? onAsk : say;
    setSending(true);
    try {
      const kept = await post(body);
      // Someone may have gone on typing.
      if (kept) onType((now) => (now === typed ? "" : now));
      setFailed(null);
    } catch (error) {
      setFailed(error instanceof Error ? error : new Error(String(error)));
    }
    setSending(false);
  };
  const onSubmit = (event: FormEvent) => {
    event.preventDefault();
    void send(false);
  };
  const author = ({ actor }: Said) =>
    actor.type === "person" ? nameOf(campaign, actor.user) : words.history.ai;
  return (
    <>
      {talk.data?.length === 0 ? (
        <p className="mb-4 text-ink-muted">{words.discussion.none}</p>
      ) : null}
      <ul aria-label={words.discussion.entries}>
        {talk.data?.map((said) => {
          const { id, actor, at, body } = said;
          const robot = actor.type !== "person";
          return (
            <Message key={id} who={author(said)} robot={robot} when={when.format(at)}>
              <Body body={body} files={files} onShow={onShow} />
              {robot && !POINTS_AT.test(body) ? (
                <p className="text-sm text-ink-muted">{words.discussion.noSource}</p>
              ) : null}
            </Message>
          );
        })}
      </ul>
      {reading ? (
        <div className="mb-4">
          <Busy>{reading}</Busy>
        </div>
      ) : null}
      {waits ? <p className="mb-4 text-ink-muted">{text.board.ai.waits}</p> : null}
      <form ref={form} data-talk="" onSubmit={onSubmit} className="grid gap-2">
        <TextField
          label={words.discussion.write}
          lines={3}
          value={typed}
          error={missing ? words.discussion.missing : null}
          onChange={(event) => {
            setMissing(false);
            onType(event.target.value);
          }}
          onKeyDown={(event) => {
            if (event.key === "Enter" && (event.ctrlKey || event.metaKey)) {
              event.preventDefault();
              void send(false);
            }
          }}
        />
        <ErrorNotice error={failed ?? talk.error} />
        <div className="flex gap-2">
          <Button type="submit" working={sending}>
            {words.discussion.send}
          </Button>
          {onAsk ? (
            <Button
              working={sending}
              onClick={() => {
                void send(true);
              }}
            >
              <Icon name="robot" />
              {words.discussion.askAi}
            </Button>
          ) : null}
        </div>
      </form>
    </>
  );
}

export function PanelHistory({ campaign, card }: { campaign: CampaignBoard; card: string }) {
  const { data, error } = useHistory(card);
  if (error) return <ErrorNotice error={error} />;
  if (!data) return <Busy>{text.board.loading}</Busy>;
  const events = eventsOf(campaign, data);
  if (events.length === 0) return <p className="text-ink-muted">{words.history.none}</p>;
  return (
    <ul aria-label={words.history.title}>
      {events.map(({ id, who, robot, at, what, facts }) => (
        <Message key={id} icon who={who} robot={robot} when={when.format(at)} facts={facts}>
          {what}
        </Message>
      ))}
    </ul>
  );
}
