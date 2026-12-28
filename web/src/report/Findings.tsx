import { Fragment } from "react";

import type { CampaignBoard } from "../api/board";
import type { Finding, Fix, ForClient, Written } from "../api/report";
import { filesOf } from "../board/detail";
import { FileDrawing } from "../board/EvidenceFile";
import { fill, text } from "../text/en";
import { Icon } from "../ui/Icon";
import { Notice } from "../ui/Notice";
import { HiddenLines } from "./HiddenLine";
import { type Editing, ReportParagraph } from "./ReportParagraph";

const words = text.report;
const { sources, other } = words.findings;

/** From what was seen, over what explains it, to the cause. */
function Chain({ finding, onSource }: { finding: Finding } & Pick<Editing, "onSource">) {
  return (
    <fieldset
      aria-label={words.findings.chain}
      className="my-3 min-w-0 flex flex-col items-stretch md:flex-row"
    >
      {finding.chain.map(({ card, kind, title }, index) => (
        <Fragment key={card}>
          {index > 0 ? (
            <span
              aria-hidden="true"
              className="h-4 w-0.75 flex-none self-center bg-thread md:h-0.75 md:w-6"
            />
          ) : null}
          <button
            type="button"
            // Or Safari's Tab key skips it.
            tabIndex={0}
            onClick={() => {
              onSource(card);
            }}
            className={`flex min-w-0 flex-1 cursor-pointer flex-col items-start rounded-m border bg-surface-field px-3 py-2 text-left text-sm wrap-anywhere hover:tint-hover ${kind === "root_cause" ? "border-cause" : "border-border-control"}`}
          >
            <span data-kind-colour={kind} className="flex items-center gap-1.5 kind-ink">
              <Icon name={kind} size={13} />
              {text.board.kinds[kind]}
            </span>
            <span className="block text-base font-semibold">{title}</span>
          </button>
        </Fragment>
      ))}
    </fieldset>
  );
}

function Proof({ campaign, files }: { campaign: CampaignBoard; files: Finding["files"] }) {
  const shown = files.flatMap(({ card, file, run }) => {
    const found = filesOf(campaign, card).find(({ id }) => id === file);
    return found ? [{ file: found, run }] : [];
  });
  if (shown.length === 0) return null;
  return (
    <div className="my-3 grid gap-3 md:grid-cols-2">
      {shown.map(({ file, run }) => (
        <figure key={file.id} className="min-w-0">
          <div className="rounded-m border border-border-control bg-surface-file p-3">
            <FileDrawing file={file} />
          </div>
          <figcaption className="mt-1.5 text-sm text-ink-muted">
            {fill(words.findings.file, {
              what: file.body || file.title,
              source: file.drawn ? sources[file.drawn] : other,
              run,
            })}
          </figcaption>
        </figure>
      ))}
    </div>
  );
}

type Props = { written: Written; client: ForClient | null; editing: Editing };

/** One for each confirmed cause. */
export function Findings({ written: { findings, sentences }, client, editing }: Props) {
  const none = client ? words.client.noFindings : words.findings.none;
  const all = findings.map((finding, index) => (
    <section key={finding.card} aria-labelledby={`finding-${finding.card}`}>
      <h4
        id={`finding-${finding.card}`}
        data-part={`finding-${finding.card}`}
        tabIndex={-1}
        className="mt-8 mb-2 title scroll-mt-5 text-xl wrap-anywhere outline-none"
      >
        {fill(words.numbered, { number: String(index + 1), title: finding.title })}
      </h4>
      {finding.reopened ? <Notice tone="look" title={words.findings.reopened} /> : null}
      <Chain finding={finding} onSource={editing.onSource} />
      {finding.says.map((id) => (
        <ReportParagraph key={id} sentence={sentences[id]} {...editing} />
      ))}
      <HiddenLines client={client} at={finding.card} />
      <Proof campaign={editing.campaign} files={finding.files} />
    </section>
  ));
  return (
    <>
      {findings.length > 0 ? all : <p className="text-ink-muted">{none}</p>}
      <HiddenLines client={client} at="findings" />
    </>
  );
}

function stateOf({ status, effort }: Fix) {
  if (status === "open") return effort;
  return (
    <span className="flex items-center gap-1 text-good">
      <Icon name="check" size={13} />
      {status === "worked" ? words.fixes.worked : words.fixes.done}
    </span>
  );
}

/** What to do about the causes. */
export function Fixes({ written: { fixes, sentences }, client, editing }: Props) {
  const none = client ? words.client.noFixes : words.fixes.none;
  const all = (
    // oxlint-disable-next-line jsx-a11y/no-redundant-roles -- without its numbers, Safari takes it for no list
    <ol role="list" className="flex flex-col">
      {fixes.map((fix, index) => (
        <li key={fix.card} className="flex gap-3 border-t border-border-soft py-3">
          <span aria-hidden="true" className="title w-5 flex-none text-xl">
            {index + 1}
          </span>
          <div className="min-w-0 flex-1">
            <div className="flex flex-wrap items-baseline justify-between gap-x-3">
              <h4 className="text-lg font-semibold wrap-anywhere">{fix.title}</h4>
              <span className="text-sm text-ink-muted">{stateOf(fix)}</span>
            </div>
            {fix.says.map((id) => (
              <ReportParagraph key={id} sentence={sentences[id]} {...editing} />
            ))}
          </div>
        </li>
      ))}
    </ol>
  );
  return (
    <>
      {fixes.length > 0 ? all : <p className="text-ink-muted">{none}</p>}
      <HiddenLines client={client} at="fixes" />
    </>
  );
}
