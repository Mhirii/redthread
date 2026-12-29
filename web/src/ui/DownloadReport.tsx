import { useMutation, useQuery } from "@tanstack/react-query";
import { useState } from "react";

import { api } from "../api";
import { unexplainedQuery } from "../api/queries";
import type { Campaign } from "../generated/Campaign";
import type { ReportChoices } from "../generated/ReportChoices";
import type { Unexplained } from "../generated/Unexplained";
import { fill, text } from "../text/en";
import { Button } from "./Button";
import type { ButtonLook } from "./buttonLook";
import { type FileEnd, ReportFileDialog, runsOf } from "./ReportFileDialog";

/** Hands a file to the browser, which puts it where downloads go. */
function save(file: Blob, name: string) {
  const address = URL.createObjectURL(file);
  const link = document.createElement("a");
  link.href = address;
  link.download = name;
  link.click();
  URL.revokeObjectURL(address);
}

type DialogProps = { campaign: Campaign; first: ReportChoices["version"]; onClose: () => void };

function OpenDialog({ campaign, first, onClose }: DialogProps) {
  const facts = useQuery(unexplainedQuery(campaign.id));
  const known = facts.isFetching ? null : (facts.data ?? null);
  const download = useMutation({
    mutationFn: async ({ end, choices }: { end: FileEnd; choices: ReportChoices }) =>
      api.reportFile(campaign.id, end, choices),
    onSuccess: (file, { end, choices: { version } }) => {
      const { name } = campaign;
      // As the server calls it. Ours can't be taken for the one of the client.
      const called = version === "internal" ? fill(text.report.internalFile, { name }) : name;
      save(file, `${called}.${end}`);
      onClose();
    },
  });
  return (
    <ReportFileDialog
      first={first}
      facts={known}
      error={download.error ?? (facts.isFetching ? null : facts.error)}
      onDownload={(version, runs, end) => {
        if (download.isPending) return;
        const { timeZone: timezone } = Intl.DateTimeFormat().resolvedOptions();
        const start = (from: Unexplained) => {
          const chosen = runsOf(from, version, runs).join(",");
          download.mutate({ end, choices: { version, runs: chosen, timezone } });
        };
        if (known) {
          start(known);
          return;
        }
        // The runs aren't known yet. A client's file also waits for a look at its facts.
        void facts.refetch({ cancelRefetch: false }).then(({ data }) => {
          if (data && version === "internal") start(data);
        });
      }}
      onClose={onClose}
    />
  );
}

/** Only for someone who can edit. */
type Props = {
  campaign: Campaign;
  look?: ButtonLook;
  /** Which one is chosen at first. */
  version?: ReportChoices["version"];
};

export function DownloadReport({ campaign, look = "plain", version = "internal" }: Props) {
  const [open, setOpen] = useState(false);
  return (
    <>
      <Button
        look={look}
        onClick={() => {
          setOpen(true);
        }}
      >
        {text.report.file.open}
      </Button>
      {open ? (
        <OpenDialog
          campaign={campaign}
          first={version}
          onClose={() => {
            setOpen(false);
          }}
        />
      ) : null}
    </>
  );
}
