import { useQuery, useQueryClient } from "@tanstack/react-query";
import { type ReactNode, useEffect, useState } from "react";

import type { CampaignBoard } from "../api/board";
import { boardQuery, openBoard, partsFor } from "../api/boardApi";
import { CantShow } from "../ui/CantShow";
import { LoadingScreen } from "../ui/LoadingScreen";
import { BoardBackend } from "./backend";

type Props = {
  campaign: string;
  /** What is said until it is there, and when it can't be. */
  loading: string;
  broken: string;
  children: (board: CampaignBoard, live: boolean) => ReactNode;
};

/** The board of a campaign, kept up to date for as long as the page is open. */
export function LiveBoard(props: Props) {
  const [tries, setTries] = useState(0);
  const onRetry = () => {
    setTries(tries + 1);
    return Promise.resolve();
  };
  return <Opened key={`${props.campaign} ${tries}`} {...props} onRetry={onRetry} />;
}

type OpenedProps = Props & { onRetry: () => Promise<void> };

function Opened({ campaign, loading, broken, children, onRetry }: OpenedProps) {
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
    if (!error) return <LoadingScreen now={loading} />;
    const what = { error, isFetching: false, refetch: onRetry };
    return <CantShow title={broken} what={what} />;
  }
  return (
    <BoardBackend
      value={{
        api: () => Promise.resolve(open.api),
        key: boardQuery(campaign).queryKey,
        parts: partsFor(board.data),
      }}
    >
      {children(board.data, error === null)}
    </BoardBackend>
  );
}
