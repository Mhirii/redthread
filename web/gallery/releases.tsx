/* A test that ran after each release, for the gallery and the tests. */
import { useQueryClient } from "@tanstack/react-query";
import { useState } from "react";

import { releasesQuery } from "../src/api/queries";
import type { Release } from "../src/generated/analysis/Release";
import { Choice } from "../src/ui/Choice";
import { Releases } from "../src/ui/Releases";

const DAYS = ["03-03", "04-01", "04-20", "05-12", "06-02"];

const at = (day: string) => Date.parse(`2026-${day}T10:00:00Z`);

export const madeRelease: Release = {
  users: 800,
  runs: DAYS.map((day, index) => ({
    id: `release-${index}`,
    campaign: "webshop",
    campaign_name: index < 3 ? "Spring" : "Summer",
    number: index + 1,
    name: index === 1 ? null : `Release 2.${index}`,
    at: at(day),
    has_new_script: index === 3,
  })),
  lines: [
    { names: ["Buyers", "Checkout"], medians: [410, 440, 480, 520, 570] },
    { names: ["Buyers", "Login"], medians: [120, 98, 97, 95, 95] },
    { names: ["Partners", "Login"], medians: [110, null, 108, 109, 112] },
    { names: ["Buyers", "Search"], medians: [118, 121, 119, 120, 120] },
  ],
  more_lines: 6,
  slower: [
    {
      names: ["Buyers", "Checkout"],
      medians: [410, 440, 480, 520, 570],
      percent: 39,
      since: at("03-03"),
      has_new_script: true,
      is_noise_known: true,
    },
  ],
  more_slower: 0,
  nearly_all: null,
};

const OPTIONS = [
  { value: "webshop", name: "With a history" },
  { value: "new", name: "Without one" },
];

/** With a history, and in a project that has none yet. */
export function ReleaseAfterRelease() {
  const queries = useQueryClient();
  useState(() => {
    queries.setQueryData(releasesQuery("webshop").queryKey, { tests: [madeRelease], left_out: 1 });
    queries.setQueryData(releasesQuery("new").queryKey, { tests: [], left_out: 0 });
  });
  const [project, setProject] = useState("webshop");
  return (
    <>
      <Choice label="Project" options={OPTIONS} chosen={project} onChoose={setProject} />
      <Releases project={project} />
    </>
  );
}
