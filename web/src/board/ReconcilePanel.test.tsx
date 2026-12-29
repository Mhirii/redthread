import { renderToStaticMarkup } from "react-dom/server";
import { expect, test } from "vitest";

import { checkoutStart } from "../api/fake/checkout";
import { ReconcilePanel } from "./ReconcilePanel";

const nothing = () => undefined;

test("a run that is on the board already isn't called new", () => {
  const { campaign } = checkoutStart();
  const [run] = campaign.runs;
  if (!run) throw new Error("The made-up campaign has a run");
  const isOn = Object.values(campaign.board.nodes).some(
    ({ content }) => content.kind.type === "symptom" && content.kind.run === run.id,
  );
  expect(isOn).toBe(true);
  const markup = renderToStaticMarkup(
    <ReconcilePanel
      byKey={false}
      campaign={campaign}
      work={{
        connected: false,
        listening: false,
        last_call: null,
        at: 0,
        seq: 0,
        jobs: [],
        news: [run],
        reconciled: null,
      }}
      chosen={null}
      onChoose={nothing}
      onDecide={nothing}
      onRest={nothing}
      onStart={nothing}
      onStop={nothing}
      onTakeBack={null}
      onOpen={nothing}
      onGoTo={nothing}
      onClose={nothing}
    />,
  );
  expect(markup).toContain("1 run to reconcile");
  expect(markup).not.toMatch(/new run|doesn('|&#x27;)t have/);
});
