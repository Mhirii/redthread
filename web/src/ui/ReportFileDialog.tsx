import { useState } from "react";

import type { ReportChoices } from "../generated/ReportChoices";
import type { Unexplained } from "../generated/Unexplained";
import { text } from "../text/en";
import { counted } from "../text/when";
import { FormDialog } from "./FormDialog";
import { ErrorNotice, Notice } from "./Notice";
import { PickOne } from "./PickOne";

const words = text.report.file;
const choices = text.report.export;

type Version = ReportChoices["version"];
type Runs = ReportChoices["runs"];

/** What to know before the file goes out. A client's file says none of it. */
export function BeforeDownload({ version, facts }: { version: Version; facts: Unexplained }) {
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
  /** Null until it is known. */
  facts: Unexplained | null;
  error: Error | null;
  /** Nothing goes to a client before its facts were there to read. */
  onDownload: (version: Version, runs: Runs) => void;
  onClose: () => void;
};

/** For whom, and how much. */
export function ReportFileDialog({ facts, error, onDownload, onClose }: Props) {
  const [version, setVersion] = useState<Version>("internal");
  const [chosen, setChosen] = useState<Runs | null>(null);
  const runs = chosen ?? (version === "client" ? "what_matters" : "every");
  return (
    <FormDialog
      title={words.open}
      hint={words.what}
      submit={words.download}
      cancel={words.cancel}
      onSubmit={() => {
        onDownload(version, runs);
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
          <span className="font-medium">{choices.length}</span>
          <PickOne
            label={choices.length}
            options={[
              { value: "every", name: choices.every },
              { value: "what_matters", name: choices.few },
            ]}
            chosen={runs}
            onChoose={(value) => {
              setChosen(value === "every" ? "every" : "what_matters");
            }}
          />
        </div>
        {facts ? <BeforeDownload version={version} facts={facts} /> : null}
        {!facts && !error && version === "client" ? <output>{words.counting}</output> : null}
        <ErrorNotice error={error} />
      </div>
    </FormDialog>
  );
}
