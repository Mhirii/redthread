import { useQuery } from "@tanstack/react-query";
import { createFileRoute, notFound } from "@tanstack/react-router";

import { DEMO_PARTS, DEMOS, fakeApi } from "../api/fake";
import { demoQuery } from "../api/queries";
import { BoardBackend } from "../board/backend";
import { BoardPage } from "../board/BoardPage";
import { text } from "../text/en";
import { BarLink } from "../ui/BarLink";
import { CantShow } from "../ui/CantShow";
import { LoadingScreen } from "../ui/LoadingScreen";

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

const NewRun = () => (
  <BarLink look="quiet" to="/demo/$board/new-run" params={{ board: "checkout" }}>
    {text.board.newRun}
  </BarLink>
);

const WriteReport = () => (
  <BarLink look="main" to="/demo/$board/report" params={{ board: "checkout" }}>
    {text.report.open}
  </BarLink>
);

function DemoBoard() {
  const { board } = Route.useParams();
  const { run, me } = Route.useSearch();
  const navigate = Route.useNavigate();
  const campaign = useQuery(demoQuery(board));
  if (campaign.error) return <CantShow title={text.board.broken} what={campaign} />;
  if (!campaign.data) return <LoadingScreen now={text.board.loading} />;
  return (
    <BoardBackend
      value={{ api: () => fakeApi(board), key: demoQuery(board).queryKey, parts: DEMO_PARTS }}
    >
      <BoardPage
        key={board}
        campaign={campaign.data}
        mark={text.board.demo}
        {...(board === "checkout" ? { newRun: <NewRun />, report: <WriteReport /> } : {})}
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
