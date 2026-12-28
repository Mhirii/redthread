import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { createFileRoute, notFound } from "@tanstack/react-router";

import { fakeApi, fakeReport } from "../api/fake";
import { demoQuery, reportQuery } from "../api/queries";
import type { Report, ReportApi } from "../api/report";
import { BoardBackend } from "../board/backend";
import { ReportPage } from "../report/ReportPage";
import { useBoardState } from "../state/board";
import { text } from "../text/en";
import { counted } from "../text/when";
import { BarLink } from "../ui/BarLink";
import { CantShow } from "../ui/CantShow";
import { LoadingScreen } from "../ui/LoadingScreen";
import { whatWentWrong } from "../ui/Notice";
import { toast } from "../ui/toast";

const words = text.report;
type Search = { run?: number; scenario?: number };
const isPlace = (value: unknown): value is number =>
  typeof value === "number" && Number.isInteger(value) && value >= 0;

export const Route = createFileRoute("/demo/$board_/report")({
  params: {
    // Only this board has measurements to report.
    parse: ({ board }) => {
      if (board !== "checkout") throw notFound();
      return { board: "checkout" as const };
    },
    stringify: ({ board }) => ({ board }),
  },
  validateSearch: ({ run, scenario }): Search => ({
    ...(isPlace(run) ? { run } : {}),
    ...(isPlace(scenario) ? { scenario } : {}),
  }),
  component: DemoReport,
});

const ownIn = ({ written }: Report) =>
  Object.values(written?.sentences ?? {}).filter(({ edited }) => edited).length;

function DemoReport() {
  const { board } = Route.useParams();
  const { run, scenario } = Route.useSearch();
  const navigate = Route.useNavigate();
  const client = useQueryClient();
  const campaign = useQuery(demoQuery(board));
  const report = useQuery(reportQuery);
  const act = useMutation({
    mutationFn: async (work: (api: ReportApi) => Promise<Report>) => work(await fakeReport()),
    onSuccess: (next) => {
      client.setQueryData(reportQuery.queryKey, next);
    },
    onError: (error) => {
      toast({ message: whatWentWrong(error) });
    },
  });
  if (campaign.error) return <CantShow title={words.broken} what={campaign} />;
  if (report.error) return <CantShow title={words.broken} what={report} />;
  if (!campaign.data || !report.data) return <LoadingScreen now={words.loading} />;
  const isUpdate = report.data.written !== null;
  return (
    <BoardBackend value={{ api: () => fakeApi(board), key: demoQuery(board).queryKey }}>
      <ReportPage
        campaign={campaign.data}
        report={report.data}
        looking={{ run: run ?? null, scenario: scenario ?? null }}
        onLook={({ run: nextRun, scenario: next }) => {
          const search = {
            ...(nextRun === null ? {} : { run: nextRun }),
            ...(next === null ? {} : { scenario: next }),
          };
          void navigate({ search, replace: true, resetScroll: false });
        }}
        onWrite={() => {
          act.mutate(async (api) => api.write(), {
            onSuccess: (next) => {
              const own = ownIn(next);
              if (!isUpdate) return;
              toast({ message: own > 0 ? counted(words.saved.own, own) : words.saved.updated });
            },
          });
        }}
        onEdit={(sentence, next) => {
          act.mutate(async (api) => api.edit(sentence, next));
        }}
        onKeep={(sentence) => {
          act.mutate(async (api) => api.keep(sentence));
        }}
        onOpen={(card) => {
          void navigate({ to: "/demo/$board", params: { board } }).then(() => {
            useBoardState.getState().open(card, { byKey: true });
          });
        }}
        end={
          <BarLink to="/demo/$board" params={{ board }}>
            {words.back}
          </BarLink>
        }
      />
    </BoardBackend>
  );
}
