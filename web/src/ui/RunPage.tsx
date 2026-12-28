import { useQuery } from "@tanstack/react-query";

import { campaignQuery, runQuery, whatIsMissing } from "../api/queries";
import { fill, text } from "../text/en";
import { LOADING_WAITS } from "../theme/times";
import { AboutRun } from "./AboutRun";
import { BoardLink } from "./BoardLink";
import { CantShow } from "./CantShow";
import { LoadingScreen } from "./LoadingScreen";
import { PageTitle } from "./PageTitle";
import { aboutRun, runName } from "./runName";

const words = text.runs;

export function RunPage({ run: id }: { run: string }) {
  const found = useQuery(runQuery(id));
  const campaign = useQuery({
    ...campaignQuery(found.data?.run.campaign ?? ""),
    enabled: found.data !== undefined,
  });
  const broken = whatIsMissing(found, campaign);
  if (broken) return <CantShow title={words.brokenOne} what={broken} />;
  if (!found.data || !campaign.data)
    return <LoadingScreen now={words.loadingOne} wait={LOADING_WAITS} />;
  const { run } = found.data;
  const name = runName(run);
  return (
    <main className="mx-auto flex max-w-300 flex-col gap-6 p-6 pb-20">
      <header className="flex flex-col gap-2 on-board">
        <BoardLink to="/campaigns/$campaign" params={{ campaign: campaign.data.id }}>
          {campaign.data.name}
        </BoardLink>
        <PageTitle tab={fill(words.tab, { name })}>{name}</PageTitle>
        <p className="text-on-board-muted">{aboutRun(run)}</p>
      </header>
      <AboutRun run={run} />
    </main>
  );
}
