import { useQuery } from "@tanstack/react-query";

import { campaignQuery, runQuery, whatIsMissing } from "../api/queries";
import { fill, text } from "../text/en";
import { LOADING_WAITS } from "../theme/times";
import { AboutRun } from "./AboutRun";
import { BoardLink } from "./BoardLink";
import { CampaignSla } from "./CampaignSla";
import { CantShow } from "./CantShow";
import { DropArea } from "./DropArea";
import { GuessedForYou } from "./GuessedForYou";
import { LoadingScreen } from "./LoadingScreen";
import { PageTitle } from "./PageTitle";
import { NoFiles, RunFiles, useAddFiles, useNotTaken } from "./RunFiles";
import { aboutRun, runName } from "./runName";
import { ScriptState } from "./ScriptState";
import { useKeptFocus } from "./useKeptFocus";

const words = text.runs;

/** A run with its files: dropping them, watching them being read, and saying what was guessed. */
export function RunPage({ run: id }: { run: string }) {
  useKeptFocus();
  const found = useQuery(runQuery(id));
  const campaign = useQuery({
    ...campaignQuery(found.data?.run.campaign ?? ""),
    enabled: found.data !== undefined,
  });
  const files = found.data?.files ?? [];
  const add = useAddFiles(id, files);
  const notTaken = useNotTaken(id);
  const broken = whatIsMissing(found, campaign);
  if (broken) return <CantShow title={words.brokenOne} what={broken} />;
  if (!found.data || !campaign.data)
    return <LoadingScreen now={words.loadingOne} wait={LOADING_WAITS} />;
  const { run, script } = found.data;
  const name = runName(run);
  const empty = files.length === 0 && notTaken.length === 0;
  return (
    <DropArea onFiles={add} className="min-h-dvh">
      <main className="mx-auto flex max-w-300 flex-col gap-6 p-6 pb-20">
        <header className="flex flex-col gap-2 on-board">
          <BoardLink to="/campaigns/$campaign" params={{ campaign: campaign.data.id }}>
            {campaign.data.name}
          </BoardLink>
          <PageTitle tab={fill(words.tab, { name })}>{name}</PageTitle>
          <p className="text-on-board-muted">{aboutRun(run)}</p>
        </header>
        {/* What someone types about the run stays when the first file changes the page around it. */}
        <div className={empty ? "flex flex-col gap-6" : "grid items-start gap-6 lg:grid-cols-5"}>
          <div className="min-w-0 lg:col-span-2">
            {empty ? <NoFiles run={id} /> : <RunFiles run={id} files={files} />}
          </div>
          <div className="flex min-w-0 flex-col gap-6 lg:col-span-3">
            {script ? <ScriptState run={id} script={script} files={files} /> : null}
            <AboutRun run={run} files={files} />
            <CampaignSla campaign={campaign.data} />
            <GuessedForYou files={files} />
          </div>
        </div>
      </main>
    </DropArea>
  );
}
