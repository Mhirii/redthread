import type { SearchResult } from "../src/generated/SearchResult";
import { boxLook } from "../src/ui/box";
import { SearchResults } from "../src/ui/ProjectSearch";

const LONG = "Weihnachtsgeschäftslastspitzentest".repeat(4);

const found: SearchResult = {
  cards: [
    {
      id: "1",
      title: "The connection pool is full",
      kind: "hypothesis",
      campaign: "a",
      campaign_name: "Release 2.4",
      line: [
        { text: "All 50 connections of Hikari", is_word: false },
        { text: "Pool", is_word: true },
        { text: " were taken from 09:31 to 09:36.", is_word: false },
      ],
    },
    { id: "2", title: LONG, kind: "evidence", campaign: "a", campaign_name: LONG, line: [] },
  ],
  files: [
    {
      id: "3",
      name: "db-metrics.csv",
      kind: "metrics",
      run: "r",
      run_number: 3,
      run_name: "Stress",
      campaign_name: "Release 2.4",
      line: [
        { text: "hikari_", is_word: false },
        { text: "pool", is_word: true },
        { text: "_active", is_word: false },
      ],
    },
  ],
  more: true,
};

/** What a search in a project found, and when it found nothing. */
export const Searching = () =>
  [found, { cards: [], files: [], more: false }].map((one) => (
    <div key={one.cards.length} className={`flex flex-col gap-4 ${boxLook}`}>
      <SearchResults found={one} />
    </div>
  ));
