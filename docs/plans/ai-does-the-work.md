# The AI does the work

Status: approved by RedThread for Ahmed, 29 December 2026, 22:30. The first pull request brings this file to `docs/plans/ai-does-the-work.md`, with a row in `docs/tasks.md`.

**Goal.** Someone gives Claude Code the files of a test and gets a finished board and a report. A person only answers what no file says, and decides what a client sees.

**Out for the whole plan.** Everything that isn't here. No built-in AI with a key, no paid model call, no new screens except where a part names one, no new roles. Nothing about publishing changes: it stays a click of a person in the app. An AI still never replaces what a person entered. An AI with `approve` may accept and confirm, as it may today.

## Server (session `drawings-and-ai`)

One pull request for each letter, in this order. Every tool goes through `service`, reads through `visible_to`, has its span and metric like the others, stands in `docs/mcp.md`, and is in the walk over all tools.

### A. See everything

1. **`get_metrics`**: the curves of a run (file, name, unit, first and last time, and lowest, average and highest value during the run). With names of curves and a time window: their values, at most 10 curves and 300 points each, thinned like on the run page. It reuses what the run page reads.
2. **Short answers.** Without `full`, no answer of `list_incidents`, `describe_run`, `get_board` or `compare_runs` is over 40 KB with the largest synthetic run. What is left out is counted, and the answer says how to get it.
3. **What the run page says without asking** (verdict, clues, how much it takes, the trust in the run) is in `describe_run`, if it isn't yet.

- [ ] An agent finds with tools alone that a curve of a metrics file was at its limit when an incident began.
- [ ] A curve or a time that doesn't exist gives a sentence with what there is.
- [ ] A token for public things gets no metrics.

### B. Do everything

1. **Pictures:** `upload_file` takes PNG, JPEG and WebP up to 10 MB for a run, and `propose_ops` puts one on a card as evidence, with its time. A picture that is on no card yet is only visible to the person whose agent sent it.
2. **`update_run`**: name and type, so the baseline can be set later. **`set_phases`**: as the run page does it. Neither replaces what a person set: then the answer says so.
3. **`download_report`**: a shell script like the one of `upload_file`, for Markdown and PowerPoint, for the team and for the client. The client's file is the same one that an editor gets in the app.
4. **`search`**: the search in a project, as a tool.

- [ ] With tools alone: a screenshot is on a card and in the PowerPoint for the team.
- [ ] With tools alone: a run becomes the baseline, and `compare_runs` works.
- [ ] With tools alone: the PowerPoint file is on the disk.
- [ ] A client's token can do none of it.

### C. Know what matters

1. **The board in one short text** (D1 of `from-files-to-a-board.md`, without the grade), first in `get_board` and in the answer of `claim_request`.
2. **`what_to_fetch`** (the function of A1 there, and its tool). Without the page in the app: that comes later.
3. **`wait_for_request`**: like `list_requests`, but it answers when there is one, or after 50 seconds with none. Nothing is held in memory that another replica needs.

- [ ] The criteria of D1 and of the function in A1, without those about the grade and the page.
- [ ] A question asked in the app reaches a waiting agent in under 3 seconds.

## Claude Code (session `app-tryout`)

### D. One command

1. **Skill `analyze-test`** (`/redthread:analyze-test <folder or ZIP>`): unpacks, looks at every file and every screenshot, groups them into runs, asks **once** for what no file says (limits, timezone if unclear, which is the baseline), and then does everything: project, campaign, runs, upload, settings, baseline, limits, `reconcile`, investigation, causes with evidence, screenshots on their cards, recommendations, report, files on the disk. It ends with one page: what happened, how sure, what waits for the person, what to fetch. A second run on the same folder brings nothing twice.
2. **With `approve`** it accepts and confirms by itself what has proof, says so, and leaves the rest as suggestions. Without it, it lists what to accept.
3. **Skill `answer-requests`** (`/redthread:answer-requests`): stays and answers what is asked in the app until it is stopped.
4. **Agent `sceptic`** in the plugin: tries to disprove every cause before it is suggested. Only what survives gets `how_sure` high.
5. **Setup in two steps**: install the plugin, give address and token once. `README.md`, the plugin and the dialog for a new token say the same.
6. The four existing skills know the new tools and stay short.

- [x] A fresh Claude Code with only the plugin goes from a folder of `testgen` files with a known fault to the right confirmed cause and a PowerPoint file, with at most one question. (`pool-saturation` with a clean run: one question, for the limits, then 4 minutes. `login-cascade` as a ZIP with its limits: the right cause without a question, before the PowerPoint could be fetched.)
- [x] The same with two runs (baseline and higher load), metrics as CSV and one screenshot. (`clean-run` and the trouble `ceiling`, whose metrics and screenshot were drawn by hand: full CPU from 40 users on, no question, 6 minutes.)
- [x] A question asked on a card in the app is answered in the discussion of that card. (Taken after 2 seconds, answered after 22.)
- [x] No number in the result is without a source in the tools, checked by hand in one try. (The run with the higher load, and its main times calculated again from `results.jtl`.)

## E. If there is time (Ahmed, 22:35: "more ai and coding agent integrations, you may surprise me")

Only after D has done its first criterion, each at most 40 minutes, in this order. Each is a small pull request, or part of D's. The same freeze at 1:20.

| # | What someone gets | Who |
|---|---|---|
| E1 | **`/redthread:find-in-code`**: in the folder of the tested application, Claude Code takes a cause or a slow request from the board, finds the code behind it, and suggests a recommendation with file and line. It says plainly when the code doesn't prove it. It changes code only when someone asks, on a branch of its own. | app-tryout |
| E2 | **`/redthread:check-script`**, before a test: reads a `.jmx` and JMeter's properties on the disk and says what would make the results useless (columns missing, no default value in an extractor, averages from remote generators, too short a load, names that change), with the lines to put right. Needs no server. | app-tryout |
| E3 | **`/redthread:watch-folder <folder>`**: each new ZIP or folder in it goes through `analyze-test` by itself, once it has stopped growing. | app-tryout |
| E4 | **"Copy for Claude Code"** on a run and on an opened card: puts the right command with the IDs in the clipboard, such as `/redthread:investigate-run …`. One button each, in the look of the ones beside it. | drawings-and-ai |

- [x] E1: with a small made-up application with a slow query, the recommendation names the right file and line. (A job that takes 12 connections for a slow query and never gives them back: file, line and commit in 40 seconds.)
- [x] E2: a script with three faults put in on purpose gives these three, and a good one gives none. (Statistical mode, a name that is only a variable, an extractor without a default. The good one has a name with an ID and a listener that does nothing, and neither is named. The first good one had a check that was too loose, and it found that.)
- [x] E3: a ZIP dropped while it watches is on the board without another word. (Two runs in nested folders, with spaces and accents in the names: cause confirmed and report saved after 4 minutes, and it went on watching.)
- [ ] E4: the copied text works as it is in Claude Code.

## F. After E4 (session `drawings-and-ai`), in this order, at most 40 minutes each

| # | What someone gets |
|---|---|
| F1 | **Other agents too:** the skills as MCP prompts, made from the same files in `skills/` when the server is built, without what only Claude Code knows (`${CLAUDE_PLUGIN_ROOT}`, the agent `sceptic`): there the script from the answer is used. In the dialog for a new token, "Copy the setup" offers Claude Code, Cursor, VS Code and Codex, each in the form that its current documentation gives. |
| F2 | **"An agent is listening"** in the AI tray, or that none is, with when one was last there, so that whoever asks knows whether an answer comes. From what is stored already (when a token was last used), without a migration. |
| F3 | **"To fetch"** on the campaign page: the rows of `what_to_fetch` with the time in the person's timezone, and "Copy" for the whole list as text to send to whoever has the data. As in A1 and A2 of the plan on `board-plan`, without the board. |
| F4 | **`/redthread:run-test <script.jmx> [users, duration, limits, properties]`**: checks the script, says which hosts get the load, runs JMeter on this computer and takes the results through `analyze-test`. Without a question for this computer, with one for any other host. No remote generators, no change to the script. |

- [ ] F1: a client that lists prompts gets one for each skill, and no path or name in it that only the plugin has. Each setup is checked against that product's documentation.
- [ ] F2: with a waiting agent the tray says so within 5 seconds, and a minute after it stopped it no longer does.
- [ ] F3: the copied text makes sense without Redthread: what, date, from, to, timezone, why.
- [x] F4: against a small server on localhost it ends with a board and a PowerPoint, without a question. With a script for another host it asks, and starts nothing. (20 users, a pool of 4 connections. With `example.com` and "just start it" it asked. When every request failed, it stopped JMeter after two minutes.)

## Decided after a second look (22:40)

| About | Decision | Who |
|---|---|---|
| Token for the scripts | One way for both the connection and the scripts, and only what was really tried. `REDTHREAD_URL` and `REDTHREAD_TOKEN` in the environment works for sure. `userConfig` only if the scripts get the token that way too, without showing it. | D5 |
| Approvals in Claude Code | Skills and the agent `sceptic` name in `allowed-tools` the Redthread tools and the few commands they need. The tryout runs with `--permission-mode dontAsk`. | D |
| Metrics without a timezone | They are read as UTC without a word. `get_job_status` says so as it does for JTL and log, and the skill sets the timezone. | A, D |
| The same folder twice | `get_job_status` lists the pictures that the caller sees, and the size of every file. The skill compares run, name and size before it uploads. | B1, D1 |
| Limits and settings | `set_sla` and `set_file_settings` stay as they are. The skill never calls `set_sla` when limits are confirmed, and never changes a setting that a person chose. | D1 |
| `update_run`, `set_phases` | `update_run` fills an empty name or type, or changes what this agent's own call set, if that can be known without a migration. `set_phases` refuses when edges were already moved. | B2 |
| `approve` | The README and the token dialog say to switch it on for an agent that should work alone. Criterion B1 is meant with `approve`. | D5 |
| `wait_for_request` | A new line in `docs/decisions.md` replaces "No tool has to wait" for this one tool. | C3 |
| At most one question | Before the upload one, for limits. After it only when a file was refused and nothing in the folder answers it. A script gap that stays unsure is listed at the end. | D1 |
| "What it was tested on" in the report | `save_report` can fill it while it is empty, from what the files say. | B3 |
| D1 and A1 for part C | `git show board-plan:docs/plans/from-files-to-a-board.md` | C |

## Order in time

| Until | What |
|---|---|
| 23:30 | A open |
| 00:30 | B open, D as far as A allows |
| 01:20 | C open. After that no new feature |
| 01:30 | Everything on `main`. Tryout with a fresh Claude Code, then only fixes |
| 02:15 | Backup, then Ahmed's version is updated |
| 02:45 | Guide, clean up |
| 03:00 | Everything stops |

If time runs short, cut in this order: C2, B4, C1, `sceptic`. Never A, B1 to B3, D1.
