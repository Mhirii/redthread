import "../src/theme/deck.css";

import { Suspense, use, useState } from "react";

import { checkoutStart } from "../src/api/fake/checkout";
import { reportOf } from "../src/api/fake/report";
import { slidesOf } from "../src/report/slides";
import { HiddenLines } from "../src/report/HiddenLine";
import { Checkbox } from "../src/ui/Checkbox";

const { campaign } = checkoutStart();

/** On, off, and what can't be ticked. */
export function Ticking() {
  const [ticked, setTicked] = useState(true);
  return (
    <>
      <Checkbox label="A missing index slows down checkout" ticked={ticked} onChange={setTicked} />
      <Checkbox
        label="Wait 10 s and never resend a checkout"
        hint="Recommendation. Nobody has checked this yet"
        ticked={false}
        onChange={() => {}}
        disabled
      />
      <HiddenLines
        at="findings"
        client={{
          choices: [],
          doubts: [],
          unsaid: [],
          gapNamed: false,
          hidden: [
            { at: "findings", name: "Token service only has 512 MB" },
            {
              at: "findings",
              name: "a_name_without_any_space_that_is_much_longer_than_the_line_it_has_to_fit_in",
            },
          ],
        }}
      />
    </>
  );
}

const written = reportOf(() => Promise.resolve(campaign)).write("internal");
const SHOWN = new Set(["title", "content", "overview", "3.0.chart", "3.0.table", "conclusion"]);

function Deck() {
  const slides = slidesOf(campaign, use(written), "few");
  return slides
    .filter(({ id }) => SHOWN.has(id))
    .map(({ id, body }) => (
      <div key={id} className="slide-frame my-2 max-w-90">
        {body}
      </div>
    ));
}

/** Kinds of slides, small. */
export function Slides() {
  return (
    <Suspense>
      <Deck />
    </Suspense>
  );
}
