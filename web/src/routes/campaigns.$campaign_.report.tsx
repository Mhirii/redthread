import { createFileRoute, Navigate } from "@tanstack/react-router";

import { LiveBoard } from "../board/LiveBoard";
import { OpenReport } from "../report/OpenReport";
import { useBoardState } from "../state/board";
import { text } from "../text/en";
import { BarLink } from "../ui/BarLink";

const words = text.report;
type Search = { version?: "client"; run?: number; scenario?: number };
const isPlace = (value: unknown): value is number =>
  typeof value === "number" && Number.isInteger(value) && value >= 0;

export const Route = createFileRoute("/campaigns/$campaign_/report")({
  validateSearch: ({ version, run, scenario }): Search => ({
    ...(version === "client" ? { version } : {}),
    ...(isPlace(run) ? { run } : {}),
    ...(isPlace(scenario) ? { scenario } : {}),
  }),
  component: Opened,
});

function Opened() {
  const { campaign } = Route.useParams();
  const { version, run, scenario } = Route.useSearch();
  const navigate = Route.useNavigate();
  return (
    <LiveBoard campaign={campaign} loading={words.loading} broken={words.broken}>
      {(board) =>
        // A client gets the report as a file, from an editor.
        board.project.role === "view" ? (
          <Navigate to="/campaigns/$campaign/board" params={{ campaign }} replace />
        ) : (
          <OpenReport
            id={campaign}
            campaign={board}
            version={version ?? "internal"}
            onVersion={(chosen) => {
              // The versions don't have the same runs.
              const search: Search = chosen === "client" ? { version: chosen } : {};
              void navigate({ search, replace: true, resetScroll: false });
            }}
            looking={{ run: run ?? null, scenario: scenario ?? null }}
            onLook={(next) => {
              const search: Search = {
                ...(version ? { version } : {}),
                ...(next.run === null ? {} : { run: next.run }),
                ...(next.scenario === null ? {} : { scenario: next.scenario }),
              };
              void navigate({ search, replace: true, resetScroll: false });
            }}
            onOpen={(card) => {
              void navigate({ to: "/campaigns/$campaign/board", params: { campaign } }).then(() => {
                useBoardState.getState().open(card, { byKey: true });
              });
            }}
            end={
              <BarLink to="/campaigns/$campaign/board" params={{ campaign }}>
                {words.back}
              </BarLink>
            }
          />
        )
      }
    </LiveBoard>
  );
}
