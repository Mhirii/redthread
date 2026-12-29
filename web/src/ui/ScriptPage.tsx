import { useQuery } from "@tanstack/react-query";

import { campaignQuery, runQuery, scriptQuery, whatIsMissing } from "../api/queries";
import type { ScriptResults } from "../generated/script/ScriptResults";
import { fill, text } from "../text/en";
import { LOADING_WAITS } from "../theme/times";
import { boxLook } from "./box";
import { CantShow } from "./CantShow";
import { LoadingScreen } from "./LoadingScreen";
import { ErrorNotice, Notice } from "./Notice";
import { CampaignBar } from "./PageBar";
import { PageTitle } from "./PageTitle";
import { runName } from "./runName";
import { ScriptContext } from "./ScriptContext";
import { ScriptFindings } from "./ScriptFindings";
import { ScriptState } from "./ScriptState";
import { ScriptTree } from "./ScriptTree";
import { StepDetails } from "./StepDetails";
import { useKeptFocus } from "./useKeptFocus";
import { useSteps } from "./useSteps";

const words = text.parsed;

const NOTHING: ScriptResults["elements"] = [];

/** What was read from the files of a run: what to look at first, then the whole script. */
export function ScriptPage({ run: id }: { run: string }) {
  useKeptFocus();
  const answer = useQuery(runQuery(id));
  const isRead = answer.data?.script?.state === "read";
  const script = useQuery({ ...scriptQuery(id), enabled: isRead });
  // The page also works without the names on the way to it.
  const campaign = useQuery({
    ...campaignQuery(answer.data?.run.campaign ?? ""),
    enabled: answer.data !== undefined,
  });
  const { steps, chosen, closed, jumps, look, toggle, jump } = useSteps(
    id,
    script.data?.elements ?? NOTHING,
  );
  const broken = whatIsMissing(answer, script);
  if (broken) return <CantShow title={words.broken} what={broken} />;
  if (!answer.data || (isRead && !script.data))
    return <LoadingScreen now={words.loading} wait={LOADING_WAITS} />;
  const { run, files, script: state } = answer.data;
  const name = runName(run);
  // The last answer stays while a correction is worked in, and goes when there is none any more.
  const isWorking = state?.state === "waiting" || state?.state === "reading";
  const found = isRead || isWorking ? script.data : undefined;
  const scripts = files.filter((file) => file.kind === "jmx" && !file.left_out);
  const isReading = scripts.some((file) => file.state === "waiting" || file.state === "reading");
  return (
    <ScriptContext value={{ run: id, steps, isChanging: isWorking || script.isFetching, jump }}>
      <CampaignBar campaign={campaign.data} run={{ id, name }} name={words.title} here="runs" />
      <main className="mx-auto flex max-w-300 flex-col gap-6 p-6 pb-20">
        <header className="flex flex-col gap-2 on-board">
          <PageTitle tab={fill(words.tab, { name })}>{words.title}</PageTitle>
        </header>
        {isWorking ? (
          <Notice tone="news" title={script.data ? words.working : words.reading} />
        ) : null}
        <ErrorNotice error={found ? script.error : null} />
        {state ? <ScriptState run={id} script={state} files={files} /> : null}
        {!state && isReading ? <Notice tone="news" title={words.reading} /> : null}
        {!state && scripts.length === 0 ? (
          <Notice tone="look" title={words.none}>
            {words.noneWhy}
          </Notice>
        ) : null}
        <ScriptFindings files={files} found={found} />
        {found && chosen ? (
          <div className="grid items-start gap-6 lg:grid-cols-5">
            <section
              aria-labelledby="script"
              className={`flex min-w-0 flex-col gap-4 lg:col-span-3 ${boxLook}`}
            >
              <h2 id="script" className="title text-xl">
                {words.tree.title}
              </h2>
              <ScriptTree
                steps={steps}
                chosen={chosen}
                closed={closed}
                onLook={look}
                onToggle={toggle}
              />
            </section>
            <div className="min-w-0 lg:col-span-2">
              <StepDetails step={chosen} steps={steps} found={found} jumps={jumps} />
            </div>
          </div>
        ) : null}
      </main>
    </ScriptContext>
  );
}
