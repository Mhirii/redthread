import { useState } from "react";

import type { ReportChoices } from "../generated/ReportChoices";
import type { Unexplained } from "../generated/Unexplained";
import { fill, text } from "../text/en";

import { counted } from "../text/when";
import { Checkbox } from "./Checkbox";
import { FormDialog } from "./FormDialog";
import { ErrorNotice, Notice } from "./Notice";
import { PickOne } from "./PickOne";

const words = text.report.file;
const choices = text.report.export;

type Version = ReportChoices["version"];
/** The end of its name says what kind of file it is. */
export type FileEnd = "md" | "pptx";
/** One of the two lengths, or the IDs that someone ticked. */
type Runs = "every" | "what_matters" | string[];
type Known = Pick<Unexplained, "runs">;

/** The runs that a file with this choice has. */
export function runsOf({ runs }: Known, version: Version, chosen: Runs): string[] {
  if (Array.isArray(chosen)) return chosen;
  const those =
    chosen === "every" ? runs : runs.filter(({ matters_to }) => matters_to.includes(version));
  return those.map(({ id }) => id);
}

type TicksProps = { facts: Known; ticked: string[]; onChange: (ticked: string[]) => void };

function RunTicks({ facts, ticked, onChange }: TicksProps) {
  return (
    <fieldset className="grid gap-1.5">
      <legend className="mb-1.5 font-medium">{words.runs}</legend>
      <div className="max-h-60 overflow-y-auto rounded-m border border-border-control px-3">
        {facts.runs.map(({ id, name, number }) => (
          <Checkbox
            key={id}
            label={name ?? fill(text.runs.unnamed, { number: String(number) })}
            ticked={ticked.includes(id)}
            onChange={(on) => {
              onChange(on ? [...ticked, id] : ticked.filter((it) => it !== id));
            }}
          />
        ))}
      </div>
    </fieldset>
  );
}

type BeforeProps = { version: Version; facts: Omit<Unexplained, "runs"> };

/** What to know before the file goes out. A client's file says none of it. */
export function BeforeDownload({ version, facts }: BeforeProps) {
  const { causes, limits, waiting } = facts;
  const hidden = [
    causes > 0 ? counted(words.causes, causes) : null,
    limits > 0 ? counted(words.limits, limits) : null,
  ].filter((line) => line !== null);
  return (
    <>
      {version === "client" && hidden.length > 0 ? (
        <Notice tone="look" title={words.hidden}>
          {hidden.map((line) => (
            <span key={line} className="block">
              {line}
            </span>
          ))}
        </Notice>
      ) : null}
      {version === "client" && hidden.length === 0 ? <p>{words.allExplained}</p> : null}
      {waiting > 0 ? <Notice tone="look" title={counted(words.waiting, waiting)} /> : null}
    </>
  );
}

type Props = {
  /** Which one is chosen at first. */
  first?: Version;
  /** Null until it is known. */
  facts: Unexplained | null;
  error: Error | null;
  /** Nothing goes to a client before its facts were there to read. */
  onDownload: (version: Version, runs: Runs, end: FileEnd) => void;
  onClose: () => void;
};

/** For whom, and how much. */
export function ReportFileDialog({ first = "internal", facts, error, onDownload, onClose }: Props) {
  const [version, setVersion] = useState<Version>(first);
  const [end, setEnd] = useState<FileEnd>("md");
  const [chosen, setChosen] = useState<Runs | null>(null);
  const runs = chosen ?? (version === "client" ? "what_matters" : "every");
  return (
    <FormDialog
      title={words.open}
      hint={words.what}
      submit={words.download}
      cancel={words.cancel}
      onSubmit={() => {
        onDownload(version, runs, end);
      }}
      onClose={onClose}
    >
      <div className="grid gap-4">
        <div className="grid gap-1.5">
          <span className="font-medium">{choices.who}</span>
          <PickOne
            label={choices.who}
            options={[
              { value: "internal", name: choices.us },
              { value: "client", name: choices.client },
            ]}
            chosen={version}
            onChoose={(value) => {
              setVersion(value === "client" ? "client" : "internal");
            }}
          />
        </div>
        <div className="grid gap-1.5">
          <span className="font-medium">{words.format}</span>
          <PickOne
            label={words.format}
            options={[
              { value: "md", name: words.formats.markdown },
              { value: "pptx", name: words.formats.pptx },
            ]}
            chosen={end}
            onChoose={(value) => {
              setEnd(value === "pptx" ? "pptx" : "md");
            }}
          />
        </div>
        <div className="grid gap-1.5">
          <span className="font-medium">{choices.length}</span>
          <PickOne
            label={choices.length}
            options={[
              { value: "every", name: choices.every },
              { value: "what_matters", name: choices.few },
            ]}
            chosen={Array.isArray(runs) ? "" : runs}
            onChoose={(value) => {
              setChosen(value === "every" ? "every" : "what_matters");
            }}
          />
        </div>
        {facts && facts.runs.length > 0 ? (
          <RunTicks facts={facts} ticked={runsOf(facts, version, runs)} onChange={setChosen} />
        ) : null}
        {facts ? <BeforeDownload version={version} facts={facts} /> : null}
        {!facts && !error && version === "client" ? <output>{words.counting}</output> : null}
        <ErrorNotice error={error} />
      </div>
    </FormDialog>
  );
}
