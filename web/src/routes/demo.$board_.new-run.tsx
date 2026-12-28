import { useQuery } from "@tanstack/react-query";
import { createFileRoute, notFound } from "@tanstack/react-router";

import { newRunQuery } from "../api/queries";
import { fill, text } from "../text/en";
import { BarLink } from "../ui/BarLink";
import { CantShow } from "../ui/CantShow";
import { LoadingScreen } from "../ui/LoadingScreen";
import { ReadyRun } from "../ui/ReadyRun";
import { toast } from "../ui/toast";

const words = text.results;

export const Route = createFileRoute("/demo/$board_/new-run")({
  params: {
    // The made-up run belongs to this board.
    parse: ({ board }) => {
      if (board !== "checkout") throw notFound();
      return { board: "checkout" as const };
    },
    stringify: ({ board }) => ({ board }),
  },
  validateSearch: ({ first }): { first?: true } => (first === true ? { first } : {}),
  component: DemoRun,
});

function DemoRun() {
  const { board } = Route.useParams();
  const { first = false } = Route.useSearch();
  const navigate = Route.useNavigate();
  const run = useQuery(newRunQuery(first));
  if (run.error) return <CantShow title={text.runs.brokenOne} what={run} />;
  if (!run.data) return <LoadingScreen now={text.runs.loadingOne} />;
  const { name } = run.data;
  return (
    <ReadyRun
      key={String(first)}
      run={run.data}
      end={
        <>
          <BarLink
            to="/demo/$board/new-run"
            params={{ board }}
            search={first ? {} : { first: true }}
          >
            {first ? words.seeLater : words.seeFirst}
          </BarLink>
          <BarLink to="/demo/$board" params={{ board }}>
            {words.back}
          </BarLink>
        </>
      }
      onPut={() => {
        toast({ message: fill(words.put.done, { name }) });
        void navigate({ to: "/demo/$board", params: { board } });
      }}
    />
  );
}
