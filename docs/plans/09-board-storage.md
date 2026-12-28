# 9. Board storage

Status: approved

## Goal

The board is real. Two people work on one board and see each other's changes, a client sees only what was made public, and a project can be banished or obliterated. The demo boards stay as they are.

## Overview

| # | Pull request | Swapped in `web/src/api/` | Waits for | Same time as |
|---|---|---|---|---|
| 1 | [One undo for the AI's part, and a new link](#1-one-undo-for-the-ais-part-and-a-new-link) | Nothing. The fake writes format 2. | - | 10 |
| 2 | [What each person sees](#2-what-each-person-sees) | Nothing | 1 | 10 |
| 3 | [Storing changes](#3-storing-changes) | Nothing | 2 | 10 |
| 4 | [Live updates](#4-live-updates) | Nothing | 3 | 10 |
| 5 | [Undo and two editors](#5-undo-and-two-editors) | Nothing | 4 | 6, 10 |
| 6 | [The real board, to look at](#6-the-real-board-to-look-at) | `load` | 4 | 5, 10 |
| 7 | [The real board, to work on](#7-the-real-board-to-work-on) | `change`, `accept`, `undo`, `redo` | 5, 6 | 10 |
| 8 | [Discussion and history](#8-discussion-and-history) | `talk`, `say`, `history` | 7 | 10 |
| 9 | [What a client sees](#9-what-a-client-sees) | `load`, for the view role | 8 | 10 |
| 10 | [Banish and bring back](#10-banish-and-bring-back) | New calls in `endpoints.ts` | - | 1 to 9 |
| 11 | [Obliterate](#11-obliterate) | Nothing | 9, 10 | - |
| 12 | [The obliterate dialog](#12-the-obliterate-dialog) | New calls in `endpoints.ts` | 11 | - |

- **Never swapped here:** `fillIn` (14, 15, 16), `work`, `ask`, `stop` and `takeBackReconcile` (11), `read` (11, 14, 15, 16), `upload` (14, 15, 16). `connect` exists only in the demo.
- **Pull request 10 shares a few files with the others:** `routes.rs`, `tests/routes.rs`, the generated types, `en.json` and the next migration number. Whoever merges second rebases.
- **Beside other tasks:** 1 to 5 beside tasks 5 and 8, and "After 6". 6 to 9 wait for task 8's pull request 7, and don't run beside its 9 and 10, which use the same panel and dialog. 5 and pull request 4 of "After 6" both change `scripts/replicas.mjs`. Neither waits for the other: whoever merges second rebases.

## In scope

### 1. One undo for the AI's part, and a new link

Touches `crates/core/src/board/`, `crates/core/tests/`, `web/src/board/links.ts`, `detail.ts`, `web/src/api/fake/`, `web/src/text/en.json`, generated types.

- **A fill** is a batch of an AI, not from a suggestion, with only `EditNode`, `SetTime` or `SetSide`. `who.rs` allows these on open fields only, so the log alone tells, and nothing new is stored.
  - It belongs to the newest change of the same person that still counts and touched the same content or the whole item. A move or a change of level doesn't count. Without such a change, it is a step of its own.
  - `undo` takes the change and its fills. What others did in between counts as later. `reversed` counts the fills as undone too.
  - Redo stays possible, unless the fill touched something that redo would put back.
- **New link `needs`:** from a symptom, hypothesis or root cause to an open question, shown as "depends on the answer". The prototype draws it. It comes from a suggestion, never by hand, as in the design.
- **Format 2,** with `tests/format/v2.jsonl`, before the first record is stored. The tests that expect format 1 follow, and the one that looks for every stored name also reads the new file.

Done when:

- [x] Adding a file and then letting an AI fill in its sentence, side and time is one undo and one redo, also with a colleague's change elsewhere in between.
- [x] If a colleague changed the same card in between, undo stops and names them.
- [x] Undoing a move after an AI filled in the time keeps the time.
- [x] Any series of changes, fills, undos and redos ends in the same board when replayed.
- [x] The new link works only between the kinds named, and `cases.test.ts` gives the same answers in the browser.

### 2. What each person sees

Touches `crates/core/src/board/` (new `visible.rs`), `crates/core/tests/`, generated types.

- `visible_to(&Board, Viewer) -> Board`, with `Viewer::Team(UserId)` for editors and admins, and `Viewer::Client`.
- **Team:** everything except other people's private items, by the rules in `sight.rs`. A paragraph goes when one of its cards is hidden, and an algorithm's suggestion goes when the card it was about is gone.
- **Client:** only public items, as they were last checked.
  - `shown` and its check replace the content and the current check. Every position is 0, and `was_checked` is true.
  - Every stamp names a person: the one behind an AI or algorithm, or else the one who checked the item. `Filled` is always `Person`, a time always comes from a person, and `suggested_by` and `by_person` are empty.
  - A link needs both cards, and has to fit the kinds the client sees. A problem needs a visible card, and has an empty name until the name is public.
  - `per_run` keeps only runs that a public card is about. Evidence keeps its kind of drawing, without what it reads: a drawing gets a query with empty SQL, and a file gets an ID of zeros. `via` goes from consequences.
  - No suggestions, and no report paragraphs, also after task 12: a client gets the report as a file.
- `changes(&Board, &Board) -> Changes` compares two visible boards: whole items that are new or different, and IDs that are gone. The position alone is no difference.

Done when:

- [x] For any board, applying `changes` to the old visible board gives the new one.
- [x] On random boards, a marker in every text of hidden items, unchecked edits and suggestions, and in every AI's name, is nowhere in what a client gets. The same for private items of others, as an admin.
- [x] A change that a viewer can't see gives empty changes.

### 3. Storing changes

Touches `crates/storage/` (new `board.rs`, a migration), `crates/service/src/` (new `board.rs`), `crates/api/src/` (new `board.rs`, `routes.rs`), `web/src/text/en.json`, `tests/`.

- **Tables:** `boards` has one row per campaign with the position, the format and the current board. `board_records` has one row per record, by campaign and position, with indexed columns for the batch and for the person behind it. Both hold JSON as text (`json`, not `jsonb`). Records are only ever added.
- **One change is one transaction:** lock the campaign's row, load the board, `core::change`, add the records, store the board. No row means an empty board. A stored board with an older format is replayed from its records.
- `POST /api/campaigns/{id}/board/changes` takes a batch ID made by the browser, and either ops or suggestions to accept. It answers with the position. The same batch sent twice is done once.
- `service` checks what `core` can't, also inside a suggestion: the person may edit, and every run and file belongs to this campaign. Nobody sends `Restore`, script elements or dependencies: those are for undo and algorithms.
- Each refusal of `core` gets a code and a sentence. The route takes up to 256 KiB, because a card may have 20,000 characters.
- **All board routes need the edit role until pull request 9.**
- **Metric:** suggestions accepted and denied, by the kind of who made them.

Done when:

- [x] After random changes, the stored board equals the replayed records.
- [x] Twenty changes sent at once to two servers get twenty different positions without a gap.
- [x] A run of another campaign and a viewer are refused, and a stranger gets "not found". A batch with one bad op stores nothing.
- [x] A test reads the metric after a yes and a no.

### 4. Live updates

Touches `crates/storage/src/`, `crates/service/src/`, `crates/api/src/`, `bins/redthread/src/run.rs`, `tests/`.

- Each change also sends a `NOTIFY` with the campaign and the position. So do a new and a renamed run. Each server has one listener for all its open pages.
- `GET /api/campaigns/{id}/board` is a stream of server-sent events. **The first event is the whole board** as this person sees it, with the project, runs, names of people, and whether they can undo and redo. Later ones hold only `changes`, and whatever else is different. So loading, updating and reconnecting are one path, with one place that filters.
- When the listener lost its connection, every page gets a new first event.
- An event without changes is sent only to the person who made the change, because their page waits for its position.
- The role is looked up at every event. The stream ends when it changed, when the access token runs out, and when the server stops. `AuthContext` learns when the token ends, and `server()` when to stop.
- A line every 20 seconds keeps proxies from closing the stream.
- **Metric:** open streams.

Done when:

- [x] A change on one server reaches a page on the other within a second.
- [x] A change to a private card sends nothing to anyone but its owner.
- [x] After the listener's connection is cut, every page ends up with the current board.
- [x] Someone who loses their role gets nothing more. A server with open pages stops within 30 seconds.
- [x] The metric goes up and down with the pages.

### 5. Undo and two editors

Touches `crates/storage/src/board.rs`, `crates/service/src/board.rs`, `crates/api/src/`, `scripts/replicas.mjs`, `tests/`.

- `POST .../board/undo` and `.../board/redo`, with a batch ID like a change, so that a second try doesn't undo a second step. The server finds the step from the person's own records.
- The answer has the position and the items that differ on this person's visible board. A refusal says why, with the item, who and when, as `UndoError` gives it.
- `scripts/replicas.mjs` gets a part where two people change one board through two servers, one of which is stopped on the way.

Done when:

- [x] Every case of `UndoError` that a person can reach has a test through the API. The one for hidden things names nobody. `NotYours` and `AlreadyUndone` stay tested in `core`.
- [x] Two people, two hundred changes and undos: both pages end up the same as the stored board, and nothing is lost or done twice.

### 6. The real board, to look at

Touches `web/src/api/` (new `boardApi.ts`), `web/src/routes/`, `web/src/board/`, `web/src/ui/CampaignPage.tsx`, `web/src/text/en.json`, `web/e2e/`, `scripts/benchmark.mjs`.

- The page `campaigns.$campaign_.board.tsx`, linked from the campaign, with `boardApi.ts` behind the same `BoardApi` as the demo. The stream writes into TanStack Query.
- When the stream closes, an ordinary request through `client.ts` renews the login or says what is wrong, and a new stream opens. Only if that fails, a line says that the board isn't live.
- **What isn't real yet is absent, not disabled:** adding, pasting and dropping files, loose files, the AI tray, "Ask the AI", Recheck, Reconcile, the report, everything that changes the board until pull request 7, and the discussion and history until 8. `BoardApi` says which parts it has.
- An empty board says that it is empty. When the first card arrives, the page doesn't load again.
- **Benchmark:** a board of 200 cards, from the request to the first event.

Done when:

- [x] A change sent to the server shows on the open page without a reload.
- [x] After the server was away for a minute, and after the access token ended, the page shows the current board by itself.
- [x] No part of the list above can be reached, by keyboard, paste or drop either.
- [x] `node scripts/benchmark.mjs` prints the time of the board. The accessibility check finds nothing.

### 7. The real board, to work on

Touches `web/src/api/`, `web/src/board/` (`backend.ts`, `useDrag.ts`), `web/src/text/en.json`, `web/e2e/`.

- **A person's own change shows at once.** `boardApi.ts` applies it with `apply.ts` on top of the board from the stream, until the stream reaches its position or the server refuses it. Accepting, undo and redo wait for the server.
- A colleague's change doesn't end a move, by mouse or by keyboard.
- An empty board says how to add the first card.
- `UndoRefusal` grows to what the server says, with a sentence for each. The demo uses the same ones.

Done when:

- [x] Two browsers on one board: a card added, moved, linked and confirmed in one shows in the other.
- [x] A colleague's change in the middle of a move loses nothing, by mouse and by keyboard.
- [x] A refused change goes away again, and a sentence says why.
- [x] Every action of the demo that needs no file or AI works here, by keyboard too, and survives a reload. The demo's tests still pass.

### 8. Discussion and history

Touches `crates/core/src/board/` (new `history.rs`), `crates/storage/` (a migration), `crates/service/`, `crates/api/`, `web/src/board/`, `web/src/api/`, `web/src/text/en.json`, `tests/`.

- **Discussion:** a table `messages`. A message is seen by whoever sees what it is about, and never by a client. A new one makes open pages load that discussion again.
- **History** of a card is replayed from the records. An entry appears when the card as this person sees it, with its visible links and suggestions, was different before.
  - An entry holds who, when, what kind, and the words the tab shows today. Never an `OpRecord`, because old values and hidden links are inside it. The fake gives the same entries.
  - The first thing someone sees of a card is "appeared", or it would say that the card was private before. Clients get who, when and what kind, numbered by what they see.

Done when:

- [x] Both tabs work on the real board. A message and a new entry show up in another browser.
- [x] A card that was private, then internal, starts its history with "appeared" for everyone but its owner.
- [x] No route sends an `OpRecord`.

### 9. What a client sees

Touches `crates/service/`, `crates/api/`, `web/src/board/`, `web/src/ui/CampaignPage.tsx`, `web/src/text/en.json`, `tests/`.

- The board routes open for the view role, through `Viewer::Client`. Clients never get a position. With this role, the campaign page shows the board and doesn't ask for runs.
- The board is there to look at, without any button that changes something. An empty one says that nothing is shared yet.
- They learn of a run only through a public card: its name and type, and its number when it has no name.
- **The leak test:** a marker in hidden items, unchecked edits, suggestions, messages and run names, then every route and the stream, read as a client. The same with private items, read as an admin. A new route fails the test until it is in its list.
- **The publish test:** publishing an unchecked item is refused on every route. That an AI or algorithm can neither publish nor check is already tested in `core`; task 11 repeats it for each tool.

Done when:

- [x] Both tests pass, and fail when a filter is taken out on purpose.
- [x] A hidden card and one that never existed give a client the same answer.
- [x] An edit of a public card shows a client the old text until someone checks it. Making it internal takes it off their open page.

### 10. Banish and bring back

Touches `crates/storage/` (`projects.rs`, a migration), `crates/service/src/projects.rs`, `crates/api/`, `bins/redthread/src/config.rs`, `web/src/ui/`, `web/src/api/`, `web/src/text/en.json`, `tests/`.

- Admins of the project banish it and bring it back. The date and the person are stored, and `VISIBLE` in `projects.rs` leaves it out for everyone, so every route answers "not found".
- Jobs aren't touched: a file that is being read is finished, so bringing back needs no repair.
- The projects page shows admins a list "Banished", with the days left. A name stays taken until the project is gone.
- The days are a setting, 30 by default. The words are those of [domain.md](../domain.md#deleting-a-project).

Done when:

- [x] A banished project gives "not found" on every route that names something in it, for admins too, except bringing it back.
- [x] A project banished while a file is read comes back with that file read, and with its runs and files.
- [x] An editor can't do either.

### 11. Obliterate

Touches `crates/storage/` (a migration, `objects.rs`, `s3.rs`, `queue.rs`), `crates/service/src/`, `crates/api/`, `bins/redthread/src/run.rs`, `tests/`.

- Banishing now also ends open board pages.
- `Objects` learns to list by prefix. All keys start with the project's ID.
- **Asking** locks the project's row, hides it, writes the line that stays and adds the job, in one transaction. It can't be brought back any more.
- **The job** ends open uploads, deletes the files, then the waiting jobs and the rows together, and looks again in S3 and Postgres. It can run twice. When something is left it tries again, and the project stays hidden.
- `GET /api/projects/{id}/obliteration` tells the admin who asked whether it runs, is done, or failed so far and what is left. It is the only route that still knows the project.
- **The line that stays:** the project's ID, who, when it was asked and when it was done, in a table of its own.
- The hourly job does the same with what was banished too long ago, in the name of the person who banished it.

Done when:

- [x] Afterwards, a search for the project's ID and a marker through every table and every S3 key finds only that line.
- [x] With S3 away in the middle, the project stays hidden, and the job finishes once S3 is back.
- [x] A project banished longer ago than the setting is obliterated by the hourly job, and one a day younger isn't.
- [x] Only an admin who sends the exact name gets it started.
- [x] Banishing ends an open board page. A project brought back has its board and history.

### 12. The obliterate dialog

Touches `web/src/ui/`, `web/src/api/`, `web/src/text/en.json`, `crates/api/`, `crates/storage/`, `crates/service/src/projects.rs`, `web/e2e/`, `tests/`.

- The dialog of `domain.md`: how many runs and cards and how much data, then the name to type. It then asks the route of 11 until it ends, and shows one of the four lines, or the plain one with what is left.

Done when:

- [x] The button works only with the exact name. The numbers are those of the project.
- [x] A failure is shown plainly, with no joke. By keyboard too, and the accessibility check finds nothing.

## Out of scope

| Not here | Done in |
|---|---|
| Names of script elements on cards, moving phases, time left out of the numbers | 10 |
| MCP, asking the AI, Reconcile with "Take it all back", reading run data for a drawing | 11 |
| Adding files to a board, and that a file is never more visible than its item. Until then clients get no file at all. | 14, 15, 16 |
| Red threads for a client over a hidden step | 12. Until then, a client sees a thread only when every step is public. |
| Four facts in the history: AI model, how sure, why denied, what a suggestion rests on | 11 |
| Publishing several items with one dialog | 8, pull request 10 |
| History of the whole board, zip | 17 |
| Applying the list of obliterated projects after a restore | v1, with the restore command |

## Tests

| Test | What it proves |
|---|---|
| Random changes in `core`, replayed and compared | Log, stored board and visible boards agree |
| Leak and publish test | Hidden means never sent |
| Two editors in `scripts/replicas.mjs` | Several servers, one board |
| Obliterate and search | Nothing stays. Task 10 adds its Parquet files to the search. |
| `tests/filled/` for each migration | Old data survives an update |

## Checks

The fast set, the PR set and `just merge-check` from [quality.md](../quality.md#quality-gates).

## Steps

One session: 1 to 9, then 10 to 12. Two sessions: the second takes 6 while the first builds 5. Banish and obliterate (10, 11, 12) come last, because nothing that people try first needs them. 10 can start earlier only when nothing more useful is free.

## Risks and assumptions

- **Each open page loads the board on every change.** With 200 cards and a handful of people that is cheap. The benchmark shows when it isn't.
- **A crash in the middle of an upload can leave parts in S3** that no list shows. Pull request 11 adds to the README the rule in the storage that deletes them.

### Docs to fix

| Where | Fix | PR |
|---|---|---|
| `domain.md` | What an AI fills in and undo; the link `needs`; format 2; `visible_to` exists; what a client gets of an item; viewers see more than names now | 1, 2, 9 |
| `domain.md`, deleting | Old versions, the 30 days sentence and the backup date, as decided below | 11, 12 |
| `architecture.md` | After a reconnect, the page gets the whole board again | 4 |
| `frontend.md` | The stream writes into TanStack Query, with a person's own changes on top | 6, 7 |
| `quality.md` | Where the leak and publish tests are, and the board benchmark | 6, 9 |
| `README.md` | No versions in S3, and unfinished uploads expire | 11 |
| `decisions.md` | The first three below | 4, 11 |
| `tasks.md` | Status | 12 |

## Decided for Ahmed

- **Reconnecting sends the whole board,** where `architecture.md` says everything since the last position. It is one path instead of two, and a client has no position to ask from.
- **Obliterating doesn't delete old versions in S3,** where `domain.md` says it does. `object_store` can't, so the bucket must not keep versions. RustFS doesn't unless told so, and the README says it.
- **Two sentences of `domain.md` change.** "Nobody came back for ..." is never shown, since the name is gone by then. The dialog says that backups keep a copy until they expire, without a date, because Redthread doesn't know it.
- **One new kind of link, `needs`,** though `domain.md` calls the kinds fixed. The prototype draws it, and nothing else fits.
- **Only admins of a project banish it and bring it back.** `domain.md` names them for obliterating only.
- **What an AI fills in follows from the log,** without a new field.
- **A run without a name shows its number to a client,** because the card has to call it something.
- **The team can notice that a position is missing.** `domain.md` promises gapless numbers to viewers only.
- **Obliterating after 30 days counts for the person who banished,** because someone has to be on the line that stays.

## Evidence

**1. One undo for the AI's part, and a new link.** Checked on 2026-12-28. The first four are in `crates/core/tests/board/undo.rs` and `properties.rs`.

| Criterion | How it was shown |
|---|---|
| One undo and one redo, also with a colleague in between | `what_an_ai_fills_in_is_one_undo_with_its_change`, and for the demo "what the AI fills in is undone with the change" in `adding.test.ts` |
| A colleague on the same card stops it and is named | `a_colleague_between_a_change_and_its_fill_is_in_the_way` |
| Undoing a move keeps the time | `a_move_keeps_what_was_filled_in_after_it` |
| The same board when replayed | `replaying_the_log_gives_the_same_board`, on random series that hold fills |
| `needs` only between the kinds named | The table of all pairs in `rules.rs`, and `cases.test.ts` with a hypothesis, a symptom and a root cause |

**Decided for Ahmed** while building:

- What an AI fills in on a colleague's file, without a change of one's own before it, is an undo step of its own.
- Redo ends only up to the change that the AI's part touched. Later ones can still be redone.
- The demo's story shows the new link where the prototype draws it.

**2. What each person sees.** Checked on 2026-12-28. The tests are in `crates/core/tests/board/visible.rs`.

| Criterion | How it was shown |
|---|---|
| Applying `changes` gives the new board | `changes_turn_one_visible_board_into_the_next`, for three editors and a client after every step |
| Markers for a client, and for the private items of others | `a_client_gets_nothing_hidden` and `nobody_gets_what_is_private_to_others`, on random boards. `a_public_card_tells_nothing_of_how_it_was_made` for each kind of card |
| A change that a viewer can't see is empty | `a_change_that_someone_cant_see_is_empty_for_them` |

**Decided for Ahmed** while building:

- Until the name of a problem is public, a client gets it as internal and without a check, because there is no check to name.
- A suggestion also goes when it changes a report paragraph that this person can't see.
- A card that is gone doesn't hide the paragraphs that rest on it. They say that it changed. So a paragraph that went with a private card is back for everyone once that card is removed.

**3. Storing changes.** Checked on 2026-12-28. The tests are in `tests/board.rs`, against a real server and Postgres.

| Criterion | How it was shown |
|---|---|
| The stored board equals the replayed records | `after_random_changes_the_stored_board_is_the_replayed_one`, after each of 150 batches, and once more after a stored board of an older format |
| Twenty changes at once on two servers | `changes_at_once_on_two_servers_get_their_own_positions` |
| The same change twice at once, a lost answer, a page opened during a change | `tests/at_once.rs` |
| What is refused stores nothing | `what_isnt_allowed_stores_nothing`: a run and a file of another campaign, also inside a suggestion, a viewer, a stranger, and a batch whose last op is bad |
| The metric after a yes and a no | `a_yes_and_a_no_are_counted` |

**Decided for Ahmed** while building:

- A run or file of another campaign gets the same answer as one that doesn't exist.
- An ID of a batch that someone else used is refused.
- The metric is `redthread.board.suggestions`, with who suggested it and what was decided.
- Every refusal of the board answers with 422 and its own code. A missing card isn't a 404, because the page would take that for a missing campaign.

**4. Live updates.** Checked on 2026-12-28. The tests are in `tests/live.rs`, against real servers and Postgres.

| Criterion | How it was shown |
|---|---|
| Another server within a second | `a_change_reaches_a_page_on_another_server`, also for a new and a renamed run |
| Nothing for others about a private card | `a_private_change_is_only_told_to_its_owner` |
| The current board after a cut connection | `after_a_lost_connection_every_page_is_current`: Postgres ends the listener's connection, and a change follows at once |
| A page that opens during a change has it | `a_page_opened_during_a_change_has_it`, 40 times with the change a little later each time |
| A lost role, and a server that stops | `a_page_ends_with_its_role_and_with_its_server`. `a_page_ends_with_its_access_token` for a login that runs out |
| The metric | `decisions_and_open_pages_are_counted` in `tests/board.rs` |

**Decided for Ahmed** while building:

- People are called by their email, because accounts have no name yet. The page gets those who can edit in the project, and those who once changed the board.
- A person can undo their newest 500 changes to a board.
- The page is for editors only until section 9.
- The metric is `redthread.board.pages`.
- A problem that gets a private card as its only one disappears for the others, as `core` had it before. It is the one thing about a private card that others can notice.
- A new colleague or a renamed project shows on an open page with the next change that this person can see. By itself it would tell that something hidden had changed.

**5. Undo and two editors.** Checked on 2026-12-28. The tests are in `tests/undo.rs`, against real servers and Postgres.

| Criterion | How it was shown |
|---|---|
| Every case of `UndoError` that a person can reach | `what_stops_an_undo_is_named` for nothing left, changed since, built on and public. `something_hidden_in_the_way_names_nobody`. `an_undo_that_breaks_a_rule_says_which` |
| A second try does nothing more | `a_step_answers_with_what_is_different` |
| Two people, two hundred changes and undos | `two_people_and_two_hundred_changes` on two servers: both pages equal what each may see of the stored board, that board equals its replayed records, and every batch that was answered is stored once. Both work on the same cards and get in each other's way |
| A server that stops on the way | `node scripts/replicas.mjs` |

**Decided for Ahmed** while building:

- The answer to a second try has the position but no differences. The page has them already through its live updates.
- A refusal names the item, who and when only for something that this person can see.
- Something built on is named with who did it, but without a time, because `core` doesn't keep one there.

**6. The real board, to look at.** Checked on 2026-12-28. The tests are in `web/e2e/real-board.spec.mjs`.

| Criterion | How it was shown |
|---|---|
| A change shows without a reload | `a change shows on the open board`, from an empty board to the first card and back |
| Current again after the server was away, and after the access token ended | `a board that lost its server is current again by itself`, with something in between that stops answering |
| Nothing from the list can be reached | `what the board can't do yet is not there`: keys, mouse, paste and drop, and nothing was sent |
| The benchmark, and accessibility | The benchmark is written and not measured yet. The three tests above check the accessibility |

**Decided for Ahmed** while building:

- The bar has "Runs and files", which leads back to the campaign. The drawings have no way back.
- The opened card shows who can see it as a word, because it can't be changed yet.
- A piece of evidence shows its name and its words, and not yet what is in its file.
- The board tries again every 3 seconds while it isn't live.

**7. The real board, to work on.** Checked on 2026-12-28. The tests are in `web/e2e/real-board.spec.mjs`.

| Criterion | How it was shown |
|---|---|
| A card added, moved, linked and confirmed in one browser shows in the other | `two people work on one board`, with one login each |
| A colleague's change in the middle of a move | `a colleague's change in the middle of a move loses nothing`, by mouse and by keyboard, and the same place after a reload |
| A refused change goes away, with a sentence | `a change that is refused goes away again, and a line says why`. It shows until the answer comes. |
| Every action without a file or an AI, by keyboard, after a reload | `the work on a board, by keyboard, is there after a reload` |

**Decided for Ahmed** while building:

- The changes of one person are sent one after the other. One that waits for a lost answer holds up those after it, because they can build on it.
- A colleague's new text waits while a person is typing in the same field. What they save then replaces it, and the history says so.
- A change whose answer is lost is sent once more after 3 seconds, with the same ID, so it is done once. If that fails too, it goes away and the line says that the server can't be reached.
- The board goes to a new card as soon as it shows, on the demo too. Waiting for the server could close a card that was opened in the meantime.
- Someone else's change in the way of an undo is named: "ana changed “…” since, so it stays."

**8. Discussion and history.** Checked on 2026-12-28.

| Criterion | How it was shown |
|---|---|
| Both tabs work, and reach another browser | `two people work on one board` in `web/e2e/real-board.spec.mjs`, and `tests/talk.rs` for the server |
| A card that was private starts with "appeared" for everyone but its owner | `a_card_that_was_private_only_tells_its_owner` in `tests/talk.rs`, and `crates/core/tests/board/history.rs` |
| No route sends an `OpRecord` | The history has a type of its own, which holds no change. The same test looks for what a record holds. |

The history of one card took 1.2 s in a release build, for 3,200 changes of a board with 200 cards, on a busy computer.

**Decided for Ahmed** while building:

- A card that comes back, after it was private or removed, says "appeared" again. Which of the two it was isn't said.
- Messages are about cards only. Links and suggestions have no discussion on the board.
- The history gives the team the reason for ruling out, also after that was undone.
- What is said can't be changed or taken back, and undo leaves it alone, as on the demo.

**9. What a client sees.** Checked on 2026-12-28.

| Criterion | How it was shown |
|---|---|
| Both tests pass, and fail when a filter is taken out | `tests/leaks.rs`. Each of the five filters taken out alone made at least one test fail: people and runs of a client's page, the stand-in for runs, the history of a card, and events about nothing. |
| A hidden card and one that never existed | The same status and the same answer for a public card that went back to internal, an internal and a private one, in `nothing_hidden_gets_to_a_client` |
| An edit shows the old text until someone checks it, and an internal card leaves the open page | The same test for the stream, and `someone who may only look sees what is shared, and nothing to change it` in `web/e2e/real-board.spec.mjs` |

**Decided for Ahmed** while building:

- A client sees the emails of those who added or checked something public. Accounts have no other name yet.
- A run with a name goes to a client with a number below zero and without its date, because the real number tells how many runs there are.
- A campaign leads a client straight to its board. The line "What is in a campaign shows up here once it is published" is gone from the project page, because it does now.
- A client gets the history of a public card, and no discussion.
- In that history, a client reads only the name of whoever checked the card, also when someone else moved or published it.
- The question before publishing names the runs of a card, because a client then reads their names.
- What would settle a confirmed card, and the reason of a link, stay with the team. No screen shows them before publishing.
- The day a card was added goes to the client with it.

**10. Banish and bring back.** Checked on 2026-12-28. The tests are in `tests/banishing.rs` and `web/e2e/banish.spec.mjs`.

| Criterion | How it was shown |
|---|---|
| "Not found" on every route | `a_banished_project_is_there_for_nobody`, for an admin too |
| A file that is being read | `a_file_is_read_to_its_end_meanwhile` |
| An editor can't do either | `only_admins_can_do_it`, and `an editor can do neither` in the browser |

**11. Obliterate.** Checked on 2026-12-28. The tests are in `tests/obliterating.rs`, against Postgres and an S3 of the tests.

| Criterion | How it was shown |
|---|---|
| Only one line is left | `only_one_line_is_left` searches every table and every key |
| S3 away in the middle | `it_goes_on_once_s3_is_back`, and `a_worker_that_reads_a_file_of_it_stops` |
| Only what is overdue | `the_hourly_job_takes_only_what_is_overdue` |
| Only an admin with the exact name | `only_an_admin_with_the_exact_name_starts_it` |
| An open board | `an_open_board_ends_and_comes_back_whole` in `tests/banishing.rs` |

**12. The obliterate dialog.** Checked on 2026-12-28. The tests are in `web/e2e/banish.spec.mjs`.

| Criterion | How it was shown |
|---|---|
| The exact name, and the right numbers | `a project is obliterated, only with its exact name`, and `the_numbers_are_those_of_the_project` for the server |
| A failure, the keyboard and accessibility | `a banished project is obliterated, and a failure is said plainly` |

**Decided for Ahmed** while building 10 to 12:

- `BANISHED_RETENTION_DAYS` is 30, and has to be the same on servers and workers.
- The name of a banished project stays taken until it is gone.
- The hourly job works in the name of whoever banished the project.
- Obliterating twice gives "not found". Bringing back twice does nothing more.
- The amount of data counts the uploaded files only.
- After a failure, the job tries again after 10 seconds, 1, 5 and 30 minutes, and then every hour.

## Noticed, not done
