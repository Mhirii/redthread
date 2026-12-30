/* What the AI is doing, in words, and what hangs on the cards because of it. */
import type { CampaignBoard, Job, Work } from "../api/board";
import { fill, LOCALE, text } from "../text/en";
import type { CardTag } from "./Card";
import { titleOf } from "./detail";
import { type Asked, askedBy, waitingOf } from "./proposals";

const words = text.board.ai;
const { tags: TAGS, name: RECONCILE } = text.board.reconcile;

/** In characters. */
const SHORT_ANSWER = 140;

const TONES: Record<Asked["what"], CardTag["tone"]> = {
  idea: "plain",
  publish: "look",
  worked: "good",
  weaker: "look",
  stronger: "news",
  connect: "good",
  merge: "look",
  file: "news",
  reminder: "look",
  confirm: "good",
  answer: "good",
  remove: "look",
  change: "plain",
};

export const isWorking = ({ started, result }: Job) => started !== null && result === null;
export const isWaiting = ({ result }: Job) => result === null;

/** An AI says only after a while what it does. */
export const doing = ({ steps }: Job) => steps.at(-1) ?? words.starts;

export function jobName(campaign: CampaignBoard, { request }: Job): string {
  if (request.kind === "reconcile" || !request.target) return RECONCILE;
  const line = request.kind === "ask" ? words.askAbout : words.recheck;
  return fill(line, { card: titleOf(campaign, request.target.id) });
}

/** What it found, where its files can't be opened. */
export const withoutFiles = (result: string) => result.replaceAll(/:?\s*\[\d+\]/g, "");

const sentences = new Intl.Segmenter(LOCALE, { granularity: "sentence" });

/** The start of an answer, for a small message. All of it is in the discussion. */
export function shortAnswer(result: string) {
  const [first] = sentences.segment(withoutFiles(result).trim());
  const sentence = first?.segment.trim() ?? "";
  if (sentence.length <= SHORT_ANSWER) return sentence;
  // Between two words, unless one word is longer than all of it.
  const cut = sentence.slice(0, SHORT_ANSWER);
  const end = cut.lastIndexOf(" ");
  return `${end > 0 ? cut.slice(0, end) : cut}…`;
}

/** What Reconcile asks. Showing something to the client is asked in full while reviewing. */
export function decisionsOf(campaign: CampaignBoard, work: Work | undefined) {
  const all = (work?.reconciled?.proposals ?? [])
    .flatMap((id) => askedBy(campaign, id) ?? [])
    .filter(({ what }) => what !== "publish");
  const statusOf = ({ id }: Asked) => campaign.board.proposals[id]?.status ?? "denied";
  return { all, statusOf, waiting: all.filter((asked) => statusOf(asked) === "pending") };
}

/** The AI reads for it now, or nothing has come of it yet. One that only waits for an AI doesn't
 *  keep the next results from the board. */
export const isBusy = (job: Job | undefined, { reconciled }: Work) =>
  job !== undefined && (isWorking(job) || reconciled === null);

/** What stands on the edge of each card. What is being read comes first. */
export function tagsOf(campaign: CampaignBoard, work: Work | undefined): Map<string, CardTag> {
  const tags = new Map<string, CardTag>();
  for (const { card, what } of waitingOf(campaign, [])) {
    if (card && what === "publish") tags.set(card, { text: TAGS.publish, tone: TONES.publish });
  }
  if (!work) return tags;
  const { waiting } = decisionsOf(campaign, work);
  const looking = work.jobs.some((job) => job.request.kind === "reconcile" && isWaiting(job));
  for (const fact of work.reconciled?.facts ?? []) {
    // This one stays, because the card still shows how bad it was.
    if (fact.type === "gone") {
      for (const card of fact.cards) tags.set(card, { text: TAGS.gone, tone: "good" });
    } else if (fact.type !== "run" && (waiting.length > 0 || looking)) {
      tags.set(fact.card, { text: TAGS[fact.type], tone: "look" });
    }
  }
  for (const { card, what } of waiting) {
    if (card) tags.set(card, { text: TAGS[what], tone: TONES[what] });
  }
  for (const job of work.jobs.filter(isWorking)) {
    const { target } = job.request;
    if (target) tags.set(target.id, { text: doing(job), tone: "news", reading: true });
  }
  return tags;
}
