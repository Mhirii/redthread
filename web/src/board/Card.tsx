import "../theme/board.css";

import { fill, text } from "../text/en";
import { RUNS_LINE, SHORT_TITLE } from "../theme/sizes";
import { Icon } from "../ui/Icon";
import { Tag, type TagTone } from "../ui/Tag";
import type { CardLook } from "./look";
import { Seal } from "./Seal";

const words = text.board;

const STATE_COLOURS = {
  suggested: "",
  confirmed: "text-good",
  ruled_out: "text-ink-muted",
  settled: "text-good",
  open: "text-ink-muted",
};
const OPEN_COLOURS: Partial<Record<CardLook["kind"], string>> = {
  hypothesis: "text-hypothesis",
  root_cause: "text-cause",
  recommendation: "text-good",
};

function State({ card: { kind, state, status, checkAgain } }: { card: CardLook }) {
  if (!status) return null;
  if (checkAgain) {
    return (
      <span className="card-state text-symptom">
        <Icon name="warning" size={13} />
        {status}
      </span>
    );
  }
  const sealed = kind === "root_cause" && state === "confirmed";
  const colour = sealed
    ? "text-cause"
    : ((state === "open" ? OPEN_COLOURS[kind] : undefined) ?? STATE_COLOURS[state]);
  const settled = state === "confirmed" || state === "settled";
  return (
    <span className={`card-state ${colour}`}>
      {settled ? <Icon name="check" size={13} /> : null}
      {state === "ruled_out" ? <Icon name="close" size={13} /> : null}
      {status}
    </span>
  );
}

/** A symptom in every run, with its limit as a dashed line. */
function RunsLine({ values, limit }: NonNullable<CardLook["runsLine"]>) {
  const { width, height } = RUNS_LINE;
  const most = Math.max(...values, limit ?? 0, 1);
  const y = (value: number) => (height - 2 - (value / most) * (height - 8)).toFixed(1);
  const step = width / (values.length - 1);
  const points = values.map((value, index) => `${(index * step).toFixed(1)} ${y(value)}`);
  return (
    <svg
      aria-hidden="true"
      viewBox={`0 0 ${width} ${height}`}
      preserveAspectRatio="none"
      fill="none"
      className="card-line"
    >
      {limit === null ? null : (
        <path
          d={`M0 ${y(limit)}H${width}`}
          strokeDasharray="3 4"
          vectorEffect="non-scaling-stroke"
          className="stroke-ink-muted"
        />
      )}
      <path
        d={`M${points.join("L")}`}
        strokeWidth="2"
        strokeLinejoin="round"
        vectorEffect="non-scaling-stroke"
        className="stroke-symptom"
      />
    </svg>
  );
}

/** The icon and a larger title, with as many lines as the card has room for. */
function Short({ card, height }: { card: CardLook; height: number }) {
  const { line, icon, padding, most } = SHORT_TITLE;
  const room = height - padding;
  const beside = room < icon + 2 * line;
  const amount = room >= icon + SHORT_TITLE.value + line ? card.value?.amount : undefined;
  const left = room - (beside ? 0 : icon) - (amount ? SHORT_TITLE.value : 0);
  const lines = Math.max(1, Math.min(most, Math.floor(left / line)));
  return (
    <div className="card-short" data-beside={beside || undefined}>
      <Icon name={card.kind} size={24} />
      {amount ? <div className="card-short-amount">{amount}</div> : null}
      <div className="card-short-title" style={{ "--lines": lines }}>
        {card.title || card.body}
      </div>
    </div>
  );
}

function Stack({ name, count, size }: NonNullable<CardLook["stack"]>) {
  return (
    <div className="stack" data-more={size > 1 ? Math.min(2, size - 1) : undefined}>
      <span className="stack-name">{name}</span>
      <span className="stack-count">{count}</span>
    </div>
  );
}

/** What waits for a decision on it, or what the AI reads right now. */
export type CardTag = { text: string; tone: TagTone; reading?: boolean };

type Props = {
  card: CardLook;
  /** Without the files under it. Unknown until it was measured. */
  height?: number;
  current?: boolean;
  faded?: boolean;
  /** For what points at it. */
  id?: string;
  tag?: CardTag | undefined;
  /** It just came to the board, or its seal did. */
  lands?: boolean;
  sealLands?: boolean;
};

export function Card({ card, height, current = false, faded = false, id, tag, ...news }: Props) {
  const { kind, state, title, body, when, value, runsLine, stack, author } = card;
  const { without, error, about, foundBy } = card;
  const sealed = kind === "root_cause" && state === "confirmed";
  // At the bottom when there is one with room for it.
  const signed = card.status !== null || foundBy !== null;
  const maker = <Icon name={author === "ai" ? "robot" : "person"} />;
  return (
    <article
      id={id}
      aria-roledescription={words.card.type}
      aria-label={tag ? `${card.sentence} ${tag.text}.` : card.sentence}
      className="card"
      data-kind={kind}
      data-state={state}
      data-current={current || undefined}
      data-faded={faded || undefined}
      data-lands={news.lands || undefined}
      style={height === undefined ? undefined : { height }}
    >
      {tag?.reading ? <span className="card-reading" /> : null}
      {tag ? (
        <Tag tone={tag.tone} reading={tag.reading}>
          {tag.text}
        </Tag>
      ) : null}
      <div className="card-top">
        <span className="card-kind">
          <Icon name={kind} />
          {words.kinds[kind]}
        </span>
        {when ? (
          <span className="card-when">
            <span className="card-run">
              {when.run}
              {when.time ? "," : null}
            </span>
            {when.time}
          </span>
        ) : null}
        {card.isPrivate ? <Icon name="lock" /> : null}
        {signed && !sealed ? null : maker}
      </div>
      {value ? (
        <div className="card-value" data-within={value.within ?? undefined}>
          <span className="card-amount">{value.amount}</span>
          {value.line}
        </div>
      ) : null}
      {without ? <div className="card-without">{without}</div> : null}
      {title ? <div className="card-title">{title}</div> : null}
      {error ? <div className="card-body">{error}</div> : null}
      {runsLine ? <RunsLine {...runsLine} /> : null}
      {body ? <div className="card-body">{body}</div> : null}
      {about?.names ? <div className="card-body">{about.names}</div> : null}
      {about?.phases ? <div className="card-body">{about.phases}</div> : null}
      {signed ? (
        <div className="card-foot">
          {foundBy ? <span>{foundBy}</span> : <State card={card} />}
          <span>
            {kind === "hypothesis" && card.filesFor > 0 ? (
              <span className="text-good">
                {fill(words.card.for, { count: String(card.filesFor) })}
              </span>
            ) : null}
            {kind === "hypothesis" && card.filesAgainst > 0 ? (
              <span className="text-symptom">
                {fill(words.card.against, { count: String(card.filesAgainst) })}
              </span>
            ) : null}
            {sealed ? null : maker}
          </span>
        </div>
      ) : null}
      {sealed ? (
        <span className="card-seal" data-lands={news.sealLands || undefined}>
          <Seal />
          <Icon name="check" size={18} />
        </span>
      ) : null}
      {state === "ruled_out" && card.status ? (
        <span className="card-stamp">{card.status}</span>
      ) : null}
      {stack ? <Stack {...stack} /> : null}
      {height === undefined ? null : <Short card={card} height={height} />}
    </article>
  );
}
