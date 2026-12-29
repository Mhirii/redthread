import { keepPreviousData, useMutation, useQuery } from "@tanstack/react-query";
import { useState } from "react";

import { api } from "../api";
import type { CampaignBoard } from "../api/board";
import type { Version } from "../api/report";
import { campaignReportQuery, campaignQuery } from "../api/queries";
import { newId } from "../board/ids";
import type { SentenceWording } from "../generated/SentenceWording";
import { text } from "../text/en";
import { counted } from "../text/when";
import { CantShow } from "../ui/CantShow";
import { DownloadReport } from "../ui/DownloadReport";
import { LoadingScreen } from "../ui/LoadingScreen";
import { whatWentWrong } from "../ui/Notice";
import { toast } from "../ui/toast";
import { reportOf } from "./real";
import { ReportPage } from "./ReportPage";
import type { Looking } from "./Results";

const words = text.report;

type Props = {
  id: string;
  campaign: CampaignBoard;
  version: Version;
  onVersion: (version: Version) => void;
  looking: Looking;
  onLook: (looking: Looking) => void;
  onOpen: (card: string) => void;
};

/** Both versions of the report of a campaign. It is asked for again whenever the board has moved. */
export function OpenReport({ id, campaign, version: asked, ...props }: Props) {
  /** What this page wrote itself, before the stream says so. */
  const [seq, setSeq] = useState(0);
  const found = useQuery({
    ...campaignReportQuery(id, asked, Math.max(seq, campaign.board.seq)),
    placeholderData: keepPreviousData,
  });
  const named = useQuery(campaignQuery(id));
  // The one in sight, until the other one is there.
  const version = found.data?.version ?? asked;
  const write = useMutation({
    mutationFn: async () => {
      const { timeZone: timezone } = Intl.DateTimeFormat().resolvedOptions();
      return api.writeReport(id, { batch: newId(), version, timezone });
    },
    onSuccess: ({ seq: now }) => {
      setSeq((before) => Math.max(before, now));
    },
    onError: (error) => {
      toast({ message: whatWentWrong(error) });
    },
  });
  const word = useMutation({
    mutationFn: async ({ sentence, wording }: { sentence: string; wording: SentenceWording }) =>
      api.wordSentence(id, sentence, { batch: newId(), version, wording }),
    // Two at once would each start from the text before the other.
    scope: { id: `report ${id}` },
    onSuccess: ({ seq: now }) => {
      setSeq((before) => Math.max(before, now));
    },
    onError: (error) => {
      toast({ message: whatWentWrong(error) });
    },
  });
  if (!found.data) {
    if (found.error) return <CantShow title={words.broken} what={found} />;
    return <LoadingScreen now={words.loading} />;
  }
  const report = reportOf(campaign, found.data.page, version);
  const own = Object.values(report.written?.sentences ?? {}).filter(({ edited }) => edited).length;
  return (
    <ReportPage
      campaign={campaign}
      report={report}
      version={version}
      way={{ id, name: named.data?.name }}
      onShown={() => {}}
      onNameGap={() => {}}
      onWrite={() => {
        if (write.isPending) return;
        write.mutate(undefined, {
          onSuccess: () => {
            if (!report.written) return;
            toast({ message: own > 0 ? counted(words.saved.own, own) : words.saved.updated });
          },
        });
      }}
      onEdit={(sentence, said) => {
        const wording: SentenceWording =
          said === null ? { type: "written" } : { type: "own", text: said };
        word.mutate({ sentence, wording });
      }}
      onKeep={(sentence) => {
        word.mutate({ sentence, wording: { type: "still_true" } });
      }}
      next={
        named.data ? <DownloadReport campaign={named.data} look="main" version={version} /> : null
      }
      {...props}
    />
  );
}
