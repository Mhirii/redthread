import { useQuery } from "@tanstack/react-query";
import { createFileRoute } from "@tanstack/react-router";

import type { CampaignBoard } from "../api/board";
import { campaignQuery } from "../api/queries";
import { BoardPage } from "../board/BoardPage";
import { LiveBoard } from "../board/LiveBoard";
import { text } from "../text/en";
import { BarLink } from "../ui/BarLink";
import { CampaignLinks } from "../ui/PageBar";

type Looking = {
  run?: number;
  me?: true;
  /** Opened once, when the page opens. */
  card?: string;
};

export const Route = createFileRoute("/campaigns/$campaign_/board")({
  validateSearch: ({ run, me, card }): Looking => ({
    ...(typeof run === "number" ? { run } : {}),
    ...(me === true ? { me } : {}),
    ...(typeof card === "string" ? { card } : {}),
  }),
  component: Opened,
});

function Opened() {
  const { campaign } = Route.useParams();
  return (
    <LiveBoard campaign={campaign} loading={text.board.loading} broken={text.board.broken}>
      {(board, live) => <Shown id={campaign} board={board} live={live} />}
    </LiveBoard>
  );
}

function Shown({ id: campaign, board, live }: { id: string; board: CampaignBoard; live: boolean }) {
  const { run, me, card } = Route.useSearch();
  const navigate = Route.useNavigate();
  // The board also works without it.
  const about = useQuery(campaignQuery(campaign));
  const isClient = board.project.role === "view";
  const isWritten = Object.keys(board.board.paragraphs).length > 0;
  return (
    <BoardPage
      campaign={board}
      title={about.data?.name}
      live={live}
      // A client isn't given the numbers of whole runs.
      strip={!isClient}
      newRun={
        isClient ? (
          <BarLink look="quiet" to="/projects/$project" params={{ project: board.project.id }}>
            {text.board.toCampaigns}
          </BarLink>
        ) : (
          <CampaignLinks campaign={campaign} here="board" canReport />
        )
      }
      report={
        // Once it is written, the link to it is enough.
        isClient || isWritten ? null : (
          <BarLink look="main" to="/campaigns/$campaign/report" params={{ campaign }}>
            {text.report.open}
          </BarLink>
        )
      }
      open={card}
      shown={{ run: run ?? null, forYou: me ?? false }}
      onShow={(shown) => {
        const search: Looking = {
          ...(shown.run === null ? {} : { run: shown.run }),
          ...(shown.forYou ? { me: true } : {}),
        };
        void navigate({ search, replace: true });
      }}
    />
  );
}
