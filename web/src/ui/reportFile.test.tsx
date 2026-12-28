import { renderToStaticMarkup } from "react-dom/server";
import { expect, test } from "vitest";

import type { Unexplained } from "../generated/Unexplained";
import { BeforeDownload } from "./ReportFileDialog";

const shown = (version: "internal" | "client", facts: Unexplained) =>
  renderToStaticMarkup(<BeforeDownload version={version} facts={facts} />);

test("what the client's file doesn't explain is counted, and only for that file", () => {
  const facts = { causes: 1, limits: 3, waiting: 0 };
  const client = shown("client", facts);
  expect(client).toContain("1 confirmed cause<");
  expect(client).toContain("3 broken limits<");
  expect(shown("internal", facts)).toBe("");
  const none = shown("client", { causes: 0, limits: 2, waiting: 0 });
  expect(none).not.toContain("confirmed cause");
  expect(shown("client", { causes: 0, limits: 0, waiting: 0 })).toContain("Nothing confirmed");
});

test("a run without current results is named for both files", () => {
  const facts = { causes: 0, limits: 0, waiting: 2 };
  for (const version of ["internal", "client"] as const)
    expect(shown(version, facts)).toContain("2 runs aren&#x27;t in the file");
});
