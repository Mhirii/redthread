import { useQuery } from "@tanstack/react-query";
import { createFileRoute, notFound } from "@tanstack/react-router";

import { DEMOS } from "../api/fake";
import { demoQuery } from "../api/queries";
import { BoardPage } from "../board/BoardPage";
import { text } from "../text/en";
import { BoardLink } from "../ui/BoardLink";
import { Button } from "../ui/Button";
import { LoadingScreen } from "../ui/LoadingScreen";
import { ErrorNotice } from "../ui/Notice";
import { PageTitle } from "../ui/PageTitle";

type Looking = { run?: number; me?: true };

export const Route = createFileRoute("/demo/$board")({
  params: {
    parse: ({ board }) => {
      const demo = DEMOS.find((name) => name === board);
      if (!demo) throw notFound();
      return { board: demo };
    },
    stringify: ({ board }) => ({ board }),
  },
  validateSearch: ({ run, me }): Looking => ({
    ...(typeof run === "number" ? { run } : {}),
    ...(me === true ? { me } : {}),
  }),
  component: DemoBoard,
});

function DemoBoard() {
  const { board } = Route.useParams();
  const { run, me } = Route.useSearch();
  const navigate = Route.useNavigate();
  const campaign = useQuery(demoQuery(board));
  if (campaign.error) {
    return (
      <main className="mx-auto flex max-w-200 flex-col gap-4 p-6 on-board">
        <PageTitle tab={text.broken.tab}>{text.board.broken}</PageTitle>
        <ErrorNotice error={campaign.error} />
        <div>
          <Button working={campaign.isFetching} onClick={() => void campaign.refetch()}>
            {text.loading.retry}
          </Button>
        </div>
        <BoardLink to="/sessions">{text.notFound.back}</BoardLink>
      </main>
    );
  }
  if (!campaign.data) return <LoadingScreen now={text.board.loading} />;
  return (
    <BoardPage
      key={board}
      campaign={campaign.data}
      mark={text.board.demo}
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
