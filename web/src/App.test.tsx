import { renderToStaticMarkup } from "react-dom/server";
import { expect, test } from "vitest";

import { App } from "./App";

test("the empty page renders", () => {
  expect(renderToStaticMarkup(<App />)).toContain("<main");
});
