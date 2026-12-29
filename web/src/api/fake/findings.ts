/* The fixed sentences about the causes of the made-up campaign. What each one rests on is named as
   in `checkout.json`. */

export type Told = {
  text: string;
  /** The cards behind it. It is only written while all of them are proven. */
  on: string[];
  /** Once the fixes were tested, and `once` is known to have worked. */
  later?: string;
  once?: string;
};

export type ToldCause = {
  /** The card has to say this still, or its own words are used. */
  card: string;
  title: string;
  says: Told[];
};

/** What the app itself writes on a card that nobody has done yet. */
export const NOT_DONE = "Not done yet. Login failed again for 38 s in Stress 2.";

export const FINDINGS: readonly ToldCause[] = [
  {
    card: "a10",
    title: "A missing index slows down checkout",
    says: [
      {
        text: "At 1,500 users, checkout took 4.2 s for one customer in ten. The limit is 2 s. Payments slowed down with it, and 30 requests failed at the same time.",
        on: ["a1"],
      },
      {
        text: "The order service has 50 database connections. All 50 were in use from 14:31, because each checkout held one for 1.9 s while the database read 4.1 million rows to find 12. An index that would avoid this was dropped by a migration in July.",
        on: ["a6", "a10"],
      },
      {
        text: "In a trial on staging, the index brought the query from 1.9 s down to 4 ms.",
        later:
          "With the index back, the same test gave 1.2 s. The connections never went above 11 of 50.",
        once: "a11",
        on: ["a11"],
      },
    ],
  },
  {
    card: "c5",
    title: "Login stops when the token service runs out of memory",
    says: [
      {
        text: "Nobody could log in for 40 s. 118 requests failed after that, because they needed a login first.",
        on: ["c1"],
      },
      {
        text: "The token service was stopped at its 512 MB limit and took 41 s to come back. Since version 2.4 it keeps every issued token in memory, with no maximum.",
        on: ["c3", "c5"],
      },
      {
        text: "It will happen again at this load until the limit is set.",
        later:
          "It happened again in Stress 2, for 38 s. The recommended change had not been made yet.",
        on: ["c6"],
      },
    ],
  },
  {
    card: "f4",
    title: "The gateway gives up too early, then doubles the load",
    says: [
      {
        text: "At the busiest hour, 2.4% of checkouts ended in an error, starting 90 s into the peak.",
        on: ["f1"],
      },
      {
        text: "The gateway waits 3 s, while a slow checkout needs 4.2 s. It then sends the same checkout twice more, so the application gets 2.1 times the real traffic.",
        on: ["f3", "f4"],
      },
      {
        text: "A repeated checkout can also charge a customer twice. We did not see that in the test, because payments went to a sandbox.",
        on: ["f5"],
      },
    ],
  },
  {
    card: "d4",
    title: "12 minutes of the stress run do not count",
    says: [
      {
        text: "One of our load generators ran out of memory at 14:52 and stopped sending load for 12 minutes.",
        on: ["d1"],
      },
      {
        text: "A debugging listener had been left on in the test script. We left 14:50 to 15:02 out of every number in this report. The other findings do not depend on those minutes.",
        on: ["d3", "d4"],
      },
      {
        text: "We will repeat the run without it.",
        later:
          "The listener is gone. In Stress 2, all generators stayed healthy for the full hour.",
        once: "d5",
        on: ["d5"],
      },
    ],
  },
  {
    card: "i2",
    title: "The order export suffers from the same missing index",
    says: [
      { text: "Every export of more than a month stopped at 30 s. The limit is 10 s.", on: ["i1"] },
      {
        text: "It filters on the same column as checkout, so it reads the whole table too.",
        on: ["i2"],
      },
      {
        text: "Both queries filter on orders.customer_id.",
        later:
          "Once the index was back, the export took 6 s. Nobody had touched the export itself.",
        once: "a11",
        on: ["i2"],
      },
    ],
  },
];

export const SEARCH_AS_BEFORE =
  "Search did not improve, because nothing was changed there. The pause after a search was 1 s longer in the second test, which lowers the load by about 4%.";
export const MEMORY =
  "Memory of the order service grows by 240 MB an hour. That is harmless for a day, but it would need a restart within about two days.";
export const HOW =
  "Four scenarios ran at the same time, from four load generators, against the staging environment. Each scenario follows a real customer through the shop.";
export const LIMITS =
  "Every action has to stay under 1 s on average and 2 s for nine customers out of ten, with less than 1% errors. Exports may take 10 s.";
