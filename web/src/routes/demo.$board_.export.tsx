import { useQuery } from "@tanstack/react-query";
import { createFileRoute, Navigate, notFound } from "@tanstack/react-router";

import { DEMO_PARTS, fakeApi } from "../api/fake";
import { demoQuery, reportQuery } from "../api/queries";
import { BoardBackend } from "../board/backend";
import { ExportPage, FORMATS, type Format } from "../report/ExportPage";
import { text } from "../text/en";
import { BarLink } from "../ui/BarLink";
import { CantShow } from "../ui/CantShow";
import { LoadingScreen } from "../ui/LoadingScreen";

const words = text.report;
/** What isn't there is what someone sees first. */
type Search = { version?: "client"; format?: Format; length?: "few" };

export const Route = createFileRoute("/demo/$board_/export")({
  params: {
    // As for the report.
    parse: ({ board }) => {
      if (board !== "checkout") throw notFound();
      return { board: "checkout" as const };
    },
    stringify: ({ board }) => ({ board }),
  },
  validateSearch: ({ version, format, length }): Search => {
    const known = FORMATS.find((one) => one === format);
    return {
      ...(version === "client" ? { version } : {}),
      ...(known ? { format: known } : {}),
      ...(length === "few" ? { length } : {}),
    };
  },
  component: DemoExport,
});

function DemoExport() {
  const { board } = Route.useParams();
  const { version, format, length } = Route.useSearch();
  const navigate = Route.useNavigate();
  const campaign = useQuery(demoQuery(board));
  const report = useQuery(reportQuery(version ?? "internal"));
  // The other version too, so that changing to it needs no wait and keeps the focus.
  useQuery(reportQuery(version === "client" ? "internal" : "client"));
  if (campaign.error) return <CantShow title={words.broken} what={campaign} />;
  if (report.error) return <CantShow title={words.broken} what={report} />;
  if (!campaign.data || !report.data) return <LoadingScreen now={words.loading} />;
  // There is nothing to export before it is written.
  if (!report.data.written) {
    return <Navigate to="/demo/$board/report" params={{ board }} replace />;
  }
  const search = version ? { version } : {};
  return (
    <BoardBackend
      value={{ api: () => fakeApi(board), key: demoQuery(board).queryKey, parts: DEMO_PARTS }}
    >
      <ExportPage
        campaign={campaign.data}
        report={report.data}
        choices={{
          version: version ?? "internal",
          format: format ?? "pptx",
          length: length ?? "every",
        }}
        onChoose={(next) => {
          void navigate({
            search: {
              ...(next.version === "client" ? { version: next.version } : {}),
              ...(next.format === "pptx" ? {} : { format: next.format }),
              ...(next.length === "few" ? { length: next.length } : {}),
            },
            replace: true,
            resetScroll: false,
          });
        }}
        onReview={() => {
          void navigate({
            to: "/demo/$board/report",
            params: { board },
            search: { version: "client" },
          });
        }}
        end={
          <BarLink to="/demo/$board/report" params={{ board }} search={search}>
            {words.export.back}
          </BarLink>
        }
      />
    </BoardBackend>
  );
}
