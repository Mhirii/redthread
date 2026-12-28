import { useQuery, useQueryClient } from "@tanstack/react-query";
import { createFileRoute } from "@tanstack/react-router";
import { useEffect, useState } from "react";

import { boardQuery, openBoard, partsFor } from "../api/boardApi";
import { BoardBackend } from "../board/backend";
import { BoardPage } from "../board/BoardPage";
import { text } from "../text/en";
import { BarLink } from "../ui/BarLink";
import { CantShow } from "../ui/CantShow";
import { LoadingScreen } from "../ui/LoadingScreen";

type Looking = { run?: number; me?: true };

export const Route = createFileRoute("/campaigns/$campaign_/board")({
  validateSearch: ({ run, me }): Looking => ({
    ...(typeof run === "number" ? { run } : {}),
    ...(me === true ? { me } : {}),
  }),
  component: Opened,
});

function Opened() {
  const { campaign } = Route.useParams();
  const [tries, setTries] = useState(0);
  const onRetry = () => {
    setTries(tries + 1);
    return Promise.resolve();
  };
  return <CampaignBoard key={`${campaign} ${tries}`} campaign={campaign} onRetry={onRetry} />;
}

type Props = { campaign: string; onRetry: () => Promise<void> };

function CampaignBoard({ campaign, onRetry }: Props) {
  const { run, me } = Route.useSearch();
  const navigate = Route.useNavigate();
  const client = useQueryClient();
  const board = useQuery(boardQuery(campaign));
  const [open] = useState(() => openBoard(campaign, client));
  const [error, setError] = useState<Error | null>(null);
  useEffect(() => {
    const end = new AbortController();
    void open.follow(end.signal, setError);
    return () => {
      end.abort();
    };
  }, [open]);
  if (!board.data) {
    if (!error) return <LoadingScreen now={text.board.loading} />;
    const what = { error, isFetching: false, refetch: onRetry };
    return <CantShow title={text.board.broken} what={what} />;
  }
  return (
    <BoardBackend
      value={{
        api: () => Promise.resolve(open.api),
        key: boardQuery(campaign).queryKey,
        parts: partsFor(board.data),
      }}
    >
      <BoardPage
        campaign={board.data}
        live={error === null}
        newRun={
          board.data.project.role === "view" ? (
            <BarLink
              look="quiet"
              to="/projects/$project"
              params={{ project: board.data.project.id }}
            >
              {text.board.toCampaigns}
            </BarLink>
          ) : (
            <BarLink look="quiet" to="/campaigns/$campaign" params={{ campaign }}>
              {text.board.toRuns}
            </BarLink>
          )
        }
        shown={{ run: run ?? null, forYou: me ?? false }}
        onShow={(shown) => {
          const search: Looking = {
            ...(shown.run === null ? {} : { run: shown.run }),
            ...(shown.forYou ? { me: true } : {}),
          };
          void navigate({ search, replace: true });
        }}
      />
    </BoardBackend>
  );
}
