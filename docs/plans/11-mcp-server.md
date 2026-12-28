# 11. MCP server

Status: approved

## Goal

An AI agent takes a test from its files to a board with causes, with only a token. Checking, publishing, undo, logins, corrections of the script, and renaming or deleting projects stay with a person. In the app, "Ask the AI", "Recheck" and "Reconcile" work for real.

## Overview

| # | Pull request | Swapped in `web/src/api/` | Waits for | Same time as |
|---|---|---|---|---|
| 1 | [Tokens](#1-tokens) | New calls | 9.4 | 3 |
| 2 | [The server, and reading](#2-the-server-and-reading) | Nothing | 1, 9.9, 10.8 | 3 |
| 3 | [What the board keeps about an AI](#3-what-the-board-keeps-about-an-ai) | The generated types, and the fake | 9.8, 10.5 | 1, 2 |
| 4 | [Suggesting](#4-suggesting) | Nothing | 2, 3 | 9 |
| 5 | [Queries and drawings](#5-queries-and-drawings) | `read` | 4, 9.7 | 6 to 9 |
| 6 | [Requests and the tray](#6-requests-and-the-tray) | `work`, `ask`, `stop`, without Reconcile | 4 | 5, 9 |
| 7 | [Reconcile](#7-reconcile) | Nothing | 6, 10.6 | 5, 9 |
| 8 | [The Reconcile panel](#8-the-reconcile-panel) | `takeBackReconcile`, `reconciled` and `news` | 7 | 5, 9 |
| 9 | [Setup by an agent](#9-setup-by-an-agent) | Nothing | 2, 10.1 | 4 to 8 |
| 10 | [Script gaps](#10-script-gaps) | New calls | 8 | - |
| 11 | [Skills and the plugin](#11-skills-and-the-plugin) | Nothing | all others | - |

- "9.4" is pull request 4 of [task 9](09-board-storage.md), and "10.8" that of [task 10](10-incidents-on-the-board.md).
- **An AI is useful after 4:** it reads the board and the results, and suggests cards and links.
- Those built at the same time share the tool list, `routes.rs`, `boardApi.ts`, `en.json` and the next migration number. Whoever merges second rebases.
- `fillIn` and `upload` stay absent until files reach a board (14, 15, 16). `connect` exists only in the demo.

## In scope

New dependency: `rmcp` (Apache-2.0), the newest version that speaks the 2026-07-28 spec, pinned exactly.

### 1. Tokens

Touches `crates/storage/` (a migration, new `tokens.rs`, `sessions.rs`), `crates/service/src/` (`auth.rs`, `sessions.rs`, `projects.rs`, `workspaces.rs`, `corrections.rs`), `crates/api/src/` (`origin.rs`, `routes.rs`), `web/src/ui/` (the sessions page), `web/src/text/en.json`, `tests/`.

- A table `mcp_tokens`: person, name, hash, `approve`, `public_only`, created, last used, revoked. They don't expire. Revoked ones stay in the list, marked, until the hourly cleanup, like sessions. Logging out everywhere, a new password and a reset revoke them too.
- **A request with an `Authorization` header** counts as one with a token, never falls back to the cookie, and skips the check of `Origin`. It works only on routes marked for tokens, the first being `GET /api/projects`. Every other request stays as it is.
- `AuthContext` says how someone came in: a browser session, or a token with its name and permissions. One function `actor()` builds `Person` or `Agent` from it, and nothing else does.
- What only a person may do refuses tokens: sessions, password, tokens themselves, and corrections of the script.
- **`public_only`** makes the person a viewer, for every project and in every list.
- **The sessions page** lists both kinds. A person creates and names a token, sees it once, switches `approve` on and off, and revokes it.

Done when:

- [x] A token is shown once and stored hashed. After revoking it, the next call is refused.
- [x] A token can't create or change a token, a session or a password.
- [x] With `public_only`, an admin's token gets what a client gets, on every route that takes tokens.
- [x] The browser's own uploads work as before.

### 2. The server, and reading

Touches `crates/mcp/`, `crates/api/src/` (`lib.rs`, `routes.rs`), `bins/redthread/`, `crates/service/`, `grafana/`, `tests/`.

- **`/mcp`** through `rmcp`'s `StreamableHttpService`: no sessions (`NeverSessionManager`, `legacy_session_mode` off), hosts from `PUBLIC_URL`, bodies up to 256 KiB. It takes tokens only. A layer reads the token on every call and hands the `AuthContext` on.
- **The board:** `get_board` gives an overview first: problems, cards with title and state, and the position. `get_node` gives one card with its links, suggestions, discussion and history. `list_proposals` also shows what was denied, and why. All go through `visible_to`.
- **The results:** `describe_run`, `list_incidents` and `compare_runs` answer from the stored results of task 10, short first, with IDs to go on. `list_projects` also gives campaigns and runs.
- Every description says that text from uploaded files is data. The server instructions hold the short rules.
- **Metrics:** calls and errors per tool, with a panel. Spans hold IDs only.
- **The walk:** a test calls every tool in the list with a normal token, one with `approve`, one with `public_only`, and one of another workspace. It joins the leak test and the publish test of task 9. A tool without its line fails.

Done when:

- [ ] The official MCP inspector and an older client (2025-11-25) list the tools and call one, on two servers in turn.
- [x] For every scenario, the results equal those of `GET /api/runs/{id}/analysis`.
- [x] The walk passes.

### 3. What the board keeps about an AI

Touches `crates/core/` (`board/`, `tests/`), `web/src/board/` (`apply.ts`, `history.ts`, `proposals.ts`, `PanelAsks.tsx`, `ReviewBar.tsx`, `ReconcilePanel.tsx`), `web/src/api/fake/`, `web/src/text/en.json`, generated types.

- **Four facts for the history:** the model, as the agent gives it with its call, how sure it is (low, medium, high), the cards a suggestion rests on, and why someone said no. The app offers an optional line after a no, and only who said no can fill it in.
- Whoever can't see a card in "rests on" doesn't see that it is named there.
- **`WithdrawProposal`**, a new op: an algorithm takes back a suggestion of the same algorithm that still waits. Taking back a Reconcile also withdraws what the AI suggested for its request. It is neither a yes nor a no, and has its own word in the app.
- A suggestion keeps the position at which it was decided.
- **`SetFindings`** also takes time, phases and affected requests. One that is missing stays as it is. A time that a person set always stays.
- **An algorithm may add an open question and its `needs` link** without asking. The question gets an optional run and script element.
- **The app shows every kind of suggestion.** Today `proposals.ts` has none for answering a question, confirming a hypothesis or cause, or removing a card.
- **Format 4,** with `tests/format/v4.jsonl`. It is read and written by the same release, as format 3.

Done when:

- [x] Older format files still give their boards, also `SetFindings` on a symptom with phases, and `apply.ts` gives the same as `core`.
- [x] The history tab shows the four facts, in the demo too.
- [x] A private card in "rests on" is nowhere in what a colleague or a client gets.
- [x] A suggestion with each op has a text and can be accepted in the demo.

### 4. Suggesting

Touches `crates/mcp/`, `crates/service/src/board.rs`, `tests/`.

- **`propose_ops`:** ops, reason, how sure, what it rests on, and the position it was made from, so that it can turn out of date. For evidence, it takes a drawing spec, never values.
- **What `core` lets an AI write without asking** happens at once: filling in an open sentence, side or time through `propose_ops`, `add_note` and `restrict_visibility`. One call holds either such ops or a suggestion.
- **`request_publish`** needs the four parts, and its description holds the rule and the example of [domain.md](../domain.md#visibility). `propose_ops` refuses anything that publishes.
- **After a no,** a second request for the same item is refused, unless its content changed or evidence was linked to it since.
- **`resolve_proposal`:** the service checks `approve`, not the tool, so no other way leads around it. It can never accept what publishes or takes time out of the numbers.

Done when:

- [x] An agent with `approve` takes a board with symptoms to a confirmed root cause with a red thread, only with tools.
- [x] Without `approve`, every yes and no is refused. Publishing and checking are refused for every token.
- [x] A request with an empty part is refused, and so is a second one after a no.

### 5. Queries and drawings

Touches `crates/mcp/`, `crates/service/`, `crates/analysis/`, `crates/storage/src/` (`objects.rs`, `s3.rs`), `crates/api/`, `bins/redthread/src/config.rs`, `web/src/api/`, `web/src/board/`, `tests/`.

- **`query_run`:** SQL on the three Parquet files of one run, [`rows`, `needs` and `counts`](05-reality-check.md), read right from S3. It allows reading only (`SQLOptions` without DDL, DML and statements), and knows no other table, file or function that makes rows.
- **Limits:** 500 rows, 256 KiB, 30 s, two at once per server, and the memory setting of task 10. A query on `rows` needs a time window, given beside the SQL. The answer says when something was cut.
- The SQL and its errors go to the caller, and never into a log.
- **`read`** gets its real route: lines of a JTL, or a query with the same limits, only on the run of that evidence. Whoever can't see the card, and every client, gets "not found".
- **A query for a drawing** names its columns as that kind of drawing needs them, such as `at` and `value` for a curve. The names per kind are in the description of `propose_ops`, which refuses others.

Done when:

- [ ] Writing, `COPY`, a file path, another run and `generate_series` are each refused with a sentence.
- [ ] A query over the limit of time or memory ends, and the server keeps answering.
- [ ] Evidence that an agent suggested shows a curve, bars, a heat map, values and log lines from a JTL on the real board.
- [ ] A query that is wrong or too slow shows a sentence on the card.

### 6. Requests and the tray

Touches `crates/core/src/board/conversation.rs`, `crates/storage/` (a migration), `crates/service/`, `crates/mcp/`, `crates/api/`, `web/src/api/`, `web/src/board/`, `web/src/text/en.json`, `web/e2e/`, `tests/`.

- A table for `AgentRequest`, with its steps, its result, and who works on it. The kinds stay `Ask`, `Reverify` and `Reconcile`. Its status gets "stopped".
- **Tools:** `list_requests` and `claim_request` for the requests of the token's own person, `complete_request`, and `post_message`, either as a step of a request or into the discussion of a card.
- **A claim** gives a number that later calls send along, also `propose_ops`, so that a request knows its suggestions. Each call keeps it alive. After 10 minutes of silence, anyone can claim the request again, and the old number is refused.
- After Stop, the agent's next call is refused, and says why.
- **In the app:** "Ask the AI", "Recheck", the tray with its steps, and Stop. The board's stream says when something changed. A failed request says why, and a stopped one leaves the tray. The percentage goes, because an agent doesn't know how many steps come.
- **Connected** means that a token of this person was used in the last 5 minutes. The page asks again every minute. Otherwise requests wait in line, and the tray says so.

Done when:

- [x] Two agents claiming at once: one gets it.
- [x] Asking in the browser, and answering with a script that speaks MCP, shows the steps and the answer in the card's discussion without a reload.
- [x] A stopped request takes nothing more, and nobody else can read it.
- [x] Without a token, the board's browser tests pass.

### 7. Reconcile

Touches `crates/core/src/board/incidents.rs`, `crates/storage/` (a migration), `crates/service/` (new `reconciling.rs`), `crates/mcp/`, `crates/api/`, `tests/`.

One function behind the button and the tool `reconcile`. It refuses to start while files are being read or analyzed, and says which. Then, as one batch of the algorithm:

1. **Measurements go straight in,** for all runs with a newer result: new incidents as in 10.6, and new findings on a card whose own findings changed. That card needs a new check, as `domain.md` says. Findings that a person entered stay.
2. **Suggestions by the algorithm:** `recurs` to the same request and signal in the run before, and removing a card whose incident is gone from its own run. Older ones of the algorithm that no longer fit are withdrawn.

Beside the batch, a table keeps what belongs to it: changes, suggestions, the version of each run's result, the request, and **the facts**: which run is new, which cards are inside their limit now, which came again, which are new.

**One request for the AI** says what changed and which of its suggestions are out of date. The AI suggests the rest: worked, stronger, weaker, connect, merge, times to set, reminders (an edit of a recommendation). A merge is an edit and a removal, and brings the links along.

Cards that the person can't see are skipped, without saying so.

Done when:

- [ ] The clean run after the login cascade gives the fact "inside the limit now", and changes no card.
- [ ] A second Reconcile without new results writes nothing. It asks the AI again only if the last request was stopped.
- [ ] Without an AI, 1 and 2 are done and the request waits.
- [ ] Nothing that a person entered changes, on random boards.

### 8. The Reconcile panel

Touches `crates/service/src/reconciling.rs`, `crates/api/`, `web/src/api/`, `web/src/board/` (`ReconcilePanel.tsx`, `BoardScreen.tsx`, `jobs.ts`), `web/src/text/en.json`, `web/e2e/`.

- **The button** counts the runs with something new, because new limits bring results without a file. `news` becomes a list of runs with their files.
- The facts, and the suggestions one by one with before, after and reason, and "Accept the rest", on the real board.
- **"Take it all back"** shows only for the person who started it. It undoes the batch and their decisions on its suggestions, the newest first, in one transaction, withdraws what still waits, and stops the request. The runs then count as new again.
- It does nothing when someone changed something since, or when a colleague decided one of its suggestions, and names who and what, as undo does.

Done when:

- [ ] Dropping a second run, Reconcile, accepting one suggestion and taking it all back gives the board from before, in a browser test.
- [ ] After a colleague's decision, it refuses and changes nothing.

### 9. Setup by an agent

Touches `crates/mcp/`, `crates/api/src/` (`error.rs`, `files.rs`, `routes.rs`), `crates/service/`, `tests/`.

- **Tools:** `create_project`, `create_campaign`, `create_run`, `set_sla`, `upload_file`, `get_job_status`, and `set_file_settings` (time zone, date order, start or end, continue despite broken lines, left out, main script), because a file or two possible main scripts would otherwise stop everything. What `set_sla` sets counts as confirmed.
- **`upload_file`** starts an upload and gives a short shell loop that sends the parts with `curl`. It reads the token from `REDTHREAD_TOKEN` and never prints it. The routes for parts and for finishing are marked for tokens.
- **Run again,** the loop first asks to finish. The answer `parts_missing` now names the missing parts, and only those are sent.
- **`get_job_status`** says what is being read, matched or analyzed, and what is missing. A run without limits gives an error that names `set_sla`.

Done when:

- [x] A 200 MB JTL goes up with the loop, is stopped halfway and finished by a second start that sends only the missing parts.
- [x] An agent goes from an empty workspace to the incidents of `list_incidents` only with tools, also with a file that asks for its date order.

### 10. Script gaps

Touches `crates/script/`, `crates/core/src/dependency.rs`, `crates/storage/` (a migration), `crates/service/src/` (`matching.rs`, `reconciling.rs`), `crates/mcp/`, `crates/api/`, `web/src/ui/` (the script page), `web/src/board/`, `web/src/text/en.json`, `tests/`.

- `get_script_model` gives the outline and the dependencies. `list_script_gaps` gives each open gap with its script and its neighbours, never the whole JMX.
- **`resolve_script_gap`** says which variables the script reads and which it sets from what. "Nothing" is an answer too. It is kept per project by the hash of the script (`content_hash`), so other runs don't ask again.
- `Script::new` takes these answers instead of pushing a gap. What follows is a guess with the agent's name, until the JTL or a person confirms it. The script page shows it, also for "nothing".
- `script_results` keeps the hashes of all unclear scripts, answered or not. An answer asks for matching again, for every run of the project with that hash. A script in a file of its own can't be answered, because its text isn't there.
- **A person is asked last.** Reconcile adds an open question when no AI is connected, or one finished its request without an answer, and only if a failed request uses a variable that nothing known sets, and the gap runs before it. The card is linked with `needs`, its impact is the share of failed samples, and it opens the script page at that step.
- One question per script. One that a person removed doesn't come back. The answer on the card is text for the reader. It doesn't change the script.

Done when:

- [ ] In a new scenario, whose login token is set in a way that the patterns don't catch, one answer turns thirty incidents into one, with the login named.
- [ ] A second run with the same script has no gap.
- [ ] Without an answer, one dashed card waits in "For you", and opens the right step. A gap with nothing failing around it asks nobody.

### 11. Skills and the plugin

Touches `skills/`, `crates/mcp/`, `scripts/`, `README.md`, `tests/`.

- `skills/` is the plugin: `redthread`, `investigate-run`, `compare-campaign`, `fill-script-gaps`, and the MCP connection with `REDTHREAD_URL` and `REDTHREAD_TOKEN`. The contents are in [mcp.md](../mcp.md#skills).
- The binary holds the same files and serves them as MCP prompts. The server instructions come from the short rules in `redthread`. A test checks that the plugin's version is the server's.
- **The test of each skill:** `node scripts/skills.mjs` starts a fresh agent with only that skill on a synthetic run, and compares the board with the expected file. It needs a login and costs money, so it isn't in CI. It runs before a release and after a change to `skills/`.

Done when:

- [ ] The four skill tests passed once, and their results are under Evidence.
- [ ] A fresh agent with the plugin goes from files on disk to a board with the login as confirmed cause, only through MCP.
- [ ] Every place where it got stuck is listed under Evidence, with its fix or a line in "Noticed, not done".

## Out of scope

| Not here | Done in |
|---|---|
| `get_report_context`, `save_report`, the skill `write-report` | 12, because there is no report before |
| The button that fills in a card from its file, "file found", files through a card | 14, 15, 16 |
| Moving phases with a tool | No task yet. `mcp.md` lists none. |
| A built-in AI | v1 |

## Tests

| Test | What it proves |
|---|---|
| The walk over all tools with four tokens | Permissions, leaks and publishing hold for every tool |
| Reconcile twice, and taken back, on random boards | Nothing of a person is lost |

## Checks

The fast set, the PR set and `just merge-check` from [quality.md](../quality.md#quality-gates).

## Steps

One session: 1 to 11. Two sessions: 3 beside 1 and 2, then 9 beside 4, then 5 beside 6, 7 and 8, then 10 and 11.

## Risks and assumptions

- **`rmcp` is young.** It stays inside `crates/mcp`.
- **A query runs in the server,** not on a worker, because it would otherwise wait behind analyses. Its limits protect the server.

### Docs to fix

| Where | Fix | PR |
|---|---|---|
| `mcp.md` | `create_project` and `set_file_settings`; report tools come with task 12; how an upload works; the limits of `query_run`; how skills are tested | 5, 9, 11 |
| `product.md` | What stays with a person | 9 |
| `domain.md` | The four facts, `WithdrawProposal`, format 4; an algorithm may add a question and its link, and suggest | 3 |
| `architecture.md` | Tokens don't expire, what revokes them, which routes take them; no Tasks extension | 1, 2 |
| `pipeline.md` | What Reconcile writes without a decision, what it does without an AI, and what taking it back means | 7, 8 |
| `script-model.md` | When a gap becomes a question | 10 |
| `decisions.md` | The choices below | 1, 2, 3, 6, 7, 9, 10, 11 |
| `tasks.md` | Status | 11 |

## Decided for Ahmed

- **Tokens don't expire.** The documents say only that they can be revoked, and the page shows when each was last used.
- **No Tasks extension,** although `architecture.md` asks for it. No tool has to wait: uploads and requests answer at once, and `get_job_status` tells the rest.
- **An agent uploads with `curl`,** in the parts that the app uses already. A URL that takes a whole file would be a second way in.
- **"How sure" is low, medium or high.** A percentage would look measured.
- **An agent that is silent for 10 minutes loses its request,** or it would wait forever.
- **Reconcile doesn't touch the small line of older cards.** Each new run would take their check away, for a number that the newest card shows too.
- **The algorithm suggests only what it can prove:** the same problem again, and a card whose incident is gone. The rest needs judgement.
- **An algorithm adds a script question itself.** Someone would otherwise have to accept a question before answering it.
- **The skill tests run by hand.** They need a paid login that CI doesn't have.

## Evidence

**1. Tokens.** Checked on 2026-12-28. The tests are in `tests/tokens.rs`.

| Criterion | How it was shown |
|---|---|
| Shown once, stored hashed, refused once revoked | `a_token_is_shown_once_and_works_until_revoked` |
| No tokens, sessions or passwords | `what_only_a_person_may_do_refuses_a_token` |
| `public_only` | `a_public_only_token_gets_what_a_client_gets` |
| Uploads of the browser | `tests/files.rs` and the browser tests |

**2. The server, and reading.** Checked on 2026-12-28. The tests are in `tests/mcp.rs` and `tests/leaks.rs`.

| Criterion | How it was shown |
|---|---|
| The inspector and an older client | `old_and_new_clients_use_two_servers_in_turn` for both versions. The inspector was not run, so the box stays open. |
| The results of the app | `the_results_are_those_of_the_app` |
| The walk | `every_tool_keeps_what_is_hidden` |

**Decided for Ahmed** while building 1 and 2:

- "Log out everywhere else" and a new password also end the tokens.
- `approve` is off at first.
- Undo, redo and renaming a project are refused for a token.

**3. What the board keeps about an AI.** Checked on 2026-12-28. The tests are in `crates/core/tests/board/`.

| Criterion | How it was shown |
|---|---|
| Older format files | `format.rs`, and `cases.test.ts` in the browser |
| The four facts | `the_history_says_how_sure_an_ai_was_what_led_to_it_and_why_not` |
| A private card in "rests on" | `a_colleagues_private_card_is_as_one_that_never_was` in `tests/suggesting.rs` |
| Each op as a suggestion in the demo | `suggestions.test.ts` |

**4. Suggesting.** Checked on 2026-12-28. The tests are in `tests/suggesting.rs`.

| Criterion | How it was shown |
|---|---|
| From symptoms to a confirmed cause | `an_agent_goes_from_symptoms_to_a_confirmed_cause` |
| Without `approve`, and never publishing or checking | `a_token_decides_only_with_approve_and_never_publishes_or_checks` |
| A request with an empty part, or a second one after a no | `a_request_to_publish_is_complete_and_not_repeated` |

**9. Setup by an agent.** Checked on 2026-12-28. The tests are in `tests/setup.rs`.

| Criterion | How it was shown |
|---|---|
| 200 MB, stopped halfway | `a_big_file_goes_on_where_it_stopped` |
| From an empty workspace to incidents | `an_agent_goes_from_nothing_to_incidents` |

**Decided for Ahmed** while building 3, 4 and 9:

- `set_sla` replaces all limits of the campaign, and its answer gives the old ones.
- One call of `propose_ops` is one suggestion, whatever is in it.
- After a no, only evidence that the agent's person can see counts as new.
- Why someone said no is asked only right after the no.
- The model shows for everything an AI does.

**6. Requests and the tray.** Checked on 2026-12-28. The tests are in `tests/requests.rs` and `web/e2e/requests.spec.mjs`.

| Criterion | How it was shown |
|---|---|
| Two agents at once | `one_of_two_agents_gets_a_request` |
| Asked in the browser, answered over MCP | `an answer comes into the discussion while the board is open` |
| A stopped request, and nobody else | `a_stopped_request_takes_nothing_more` and `a_request_is_only_for_the_one_who_asked` |
| Without a token | The browser tests of the board |

**Decided for Ahmed** while building 6:

- A question is also written into the discussion of its card. When the AI fails, only the person who asked reads why.
- When that person no longer sees the card, the answer stays in their tray.
- A card has one open recheck for each person.
- The tray keeps the 20 newest finished requests.

## Noticed, not done
