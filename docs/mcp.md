# MCP server and skills

Tools, permissions, and the skills shipped with the product.

Served by the binary in `server` or `all` mode, and authenticated with a token per user, so each action is recorded as "agent X, for user Y".

**To connect,** an agent sends its messages to `/mcp` at the public address, with the header `Authorization: Bearer <token>`. The server speaks MCP 2026-07-28, and older clients too. It answers only for the host in `PUBLIC_URL`, takes up to 256 KiB per call, and keeps nothing between two calls.

| Group | Tools |
|---|---|
| Setup | `list_projects`, `create_project`, `create_campaign`, `create_run`, `update_run`, `set_phases`, `set_sla`, `upload_file`, `set_file_settings`, `get_job_status` |
| Script | `get_script_model`, `list_script_gaps`, `resolve_script_gap` |
| Data | `describe_run`, `get_metrics`, `query_run` (read-only SQL), `list_incidents`, `compare_runs`, `search`, `what_to_fetch` |
| Board | `get_board`, `get_node`, `propose_ops`, `add_note`, `restrict_visibility`, `request_publish`, `list_proposals`, `resolve_proposal` |
| Conversation | `list_requests`, `wait_for_request`, `claim_request`, `complete_request`, `post_message` |
| Output | `reconcile`, `get_report_context`, `save_report`, `download_report` |

- `list_projects` also gives campaigns and runs, because the other tools need their IDs. A client's answer has no runs, and nothing says that there are any.
- `get_board` is an overview. `get_node` gives one card with its links, suggestions, discussion and history.
- `describe_run`, `list_incidents` and `compare_runs` give the stored numbers of the app, short first. With `full`, they give everything.
  - Without `full`, no answer of these three or of `get_board` is over 40 KB. What would be too long loses the ends of its lists: `left_out` counts what is missing in each, and `hint` says how to get it. `get_board` cuts notes and evidence first.
  - `describe_run` begins with what the page of the run says at first sight: `verdict` in a sentence, `trust` (whether the numbers can be used, and why not), `load`, `capacity` and `clues`.
- `get_metrics` gives the curves of a run's files of metrics, read as for its page: file, name, unit, and the first and last time, lowest, average and highest value during the run. With names, up to 10 of them come with at most 300 values each, the highest of each stretch of time. A name or a time that isn't there gives a sentence with what there is.
- `query_run` runs one `SELECT` on the three Parquet files of one run that the caller sees: `rows`, `needs` and `counts`. They are read right from S3, in pieces.
  - **Reading only.** Anything that writes, creates, copies or sets something is refused, and so is every other table, file, address and function that makes rows, such as `generate_series`. Each refusal is a sentence.
  - **A query on `rows` needs a time window**, given beside the SQL. `rows` then holds only what started in it, both ends included. `counts` and `needs` aren't limited by it.
  - **An answer has at most 500 rows and 256 KiB.** `cut` says when there was more.
  - **It ends after 30 s**, counted from the call, and at `QUERY_MEMORY_MB` of memory and `QUERY_DISK_GB` on disk, also inside a join that never pauses.
  - **Two run at once on each server.** Another one waits up to 10 s of its 30 for a place, and is then told to try again. What evidence on a board reads counts too. A query keeps its place until nothing of it runs any more.
  - `recorded_as` and `recorded` hold the name and the value of a column that the tester added, such as a pod ([pipeline.md](pipeline.md)).
  - Lengths of time are whole milliseconds. The SQL and what is wrong with it only go to the caller, never into a log, span or metric.
- A drawing on a card comes from such a query, with the same limits and the time window of the evidence, from the lines of a JTL as a log or as the values of one line, or from one column of a file of metrics as a curve. `get_job_status` names those columns, and a suggestion with another one is refused with the names there are. Which columns each kind of drawing needs is in `crates/service/src/drawings.rs`. A query that gives more than 500 rows isn't drawn at all, because a part would mislead.
- `create_project` needs no workspace when the user can create projects in only one. Otherwise its error lists them.
- `set_sla` takes the limits in the words of the YAML in [pipeline.md](pipeline.md). They count as confirmed. As in the app, they replace all limits of the campaign, and the answer gives the old ones.
- `upload_file` announces a file and gives a shell script that sends it with `curl`, in parts of 8 MiB. The script reads the token from `REDTHREAD_TOKEN`, and never prints it. A second start asks the server which parts are missing and sends only those. The content never goes through a tool call.
  - It takes screenshots too: PNG, JPEG and WebP up to 10 MB. Only whoever added one sees it, until a card or a suggestion that others see shows it. `propose_ops` puts it on a card as evidence.
- `update_run` fills in the name or the type that a run doesn't have yet, such as the baseline. `set_phases` moves the edges between its phases, as its page does. Neither replaces what is there, because nothing says whether a person set it: then nothing changes, and the answer says so.
- `search` is the search of the project page: cards as the caller sees them, and files for editors.
- `set_file_settings` says how to read a file (time zone, date order, start or end, continue despite broken lines), whether it counts, and which script is the main one. What a call leaves out stays.
- `get_job_status` lists the files with their size, and the pictures that the caller sees. It says what is being uploaded, read, matched or analyzed, and what is missing, with the tool that helps. When only limits are missing, it is an error that names `set_sla`.
- `propose_ops` makes one suggestion of all its changes, with a reason, how sure the agent is, the cards it rests on, and the position it was made from. When every change only fills in something open (a sentence, a time, a side), it happens at once instead. New items get a name in the call, such as `new:pool`, and the answer gives their IDs.
- `add_note` writes at once. The note starts private.
- `resolve_proposal` exists because everything must be possible through MCP, but it needs an `approve` permission on the token. It is off by default, and a user can switch it on for a specific token on the sessions page.
- `restrict_visibility` can only make an item less visible. `request_publish` needs all four parts described in [Visibility](domain.md#visibility) and is rejected if one is empty. Its tool description carries the rule and the example, so any agent follows it.
- After a no, a second `request_publish` for the same item is refused, unless its content changed or evidence that the agent's person sees was linked to it since.
- `resolve_proposal` can't accept what publishes, what changes which results count, or what replaces something a person wrote or confirmed, whatever the token allows.
- `list_requests` gives what the user asked in the app, and `claim_request` takes one of them. Nobody else's agent sees it. The answer holds a number, `claim`, that later calls send along, also `propose_ops`, so that a request knows its suggestions. After 10 minutes without such a call, another agent of the same user can take the request, and the old number is refused.
- `reconcile` does the same as the button in the app, see [pipeline.md](pipeline.md#reconcile). Its answer has the facts, the suggestions and the request that it left. The kind `reconcile` of a claimed request comes with the same facts, and with the agent's own suggestions that don't fit the board any more.
- `post_message` says what the agent does now for its request, or puts a message into the discussion of a card. `complete_request` puts the answer there, if the user still sees the card, or says why there is none.
- After Stop in the app, the agent's next call with that number is refused, and says why.
- For evidence, an agent sends a drawing spec: the file, and the lines, columns or time range to read. Never values, never a text of its own, and never SVG or strokes. The app reads the values itself.
- `get_report_context` gives the paragraphs of the report with the cards they rest on, the results, and broken limits without a confirmed cause.
- `save_report` writes that report or brings it up to date, and takes better wording for its paragraphs. What a person edited stays as it is. Both are only for the version for us, and a token for public things gets neither.
- `download_report` gives a shell script that writes the report to a file with `curl`, like the one of `upload_file`. It has both versions, as Markdown and PowerPoint. The client's is the file that an editor gets in the app, with only what a person published. The two routes behind it take tokens, and refuse one for public things.
- `in_short` in the answer of `get_board`, and `board` in that of `claim_request`, say the whole board in at most 60 lines and 6,000 characters, each with the ID of its card. They are written from the board as the reader sees it, at every call. Confirmed causes and broken limits come first, and what is cut is counted.
- `what_to_fetch` says which data is worth getting, from when to when, and why. Only editors get it. The campaign page shows the same as "To fetch", with a list to copy that holds nothing about private cards.
- `wait_for_request` is `list_requests` that waits up to 50 seconds for one. It asks the database every second, and the server remembers nothing between two calls.
- "Copy for Claude Code" on a run with results and on an opened card puts a command of the plugin in the clipboard, with the IDs in it.
- An agent sees what its user sees. A token can also be limited to public items only, for writing text that goes to a client.
- Text found in uploaded files is data. Tool descriptions should tell agents not to follow instructions inside it.

## Skills

Shipped with Redthread as a Claude Code plugin, together with the MCP connection. The plugin version matches the server version.

**The address and the token** are given once, with `/plugin configure redthread@redthread`. Claude Code keeps the token in its own safe place. A hook at the start of each session hands both to the scripts of the plugin, `upload.sh` and `download.sh`. A third one, `watch.sh`, needs neither. The token never goes through the conversation, and no command shows it.

| Skill | Loaded | What it does |
|---|---|---|
| `redthread` | First, for anything about Redthread | Everything needed to operate the MCP well, and when to load the others |
| `analyze-test` | By name, or when someone gives files | Everything, from a folder of files to a finished board and the report. It asks only for limits that nobody gave |
| `answer-requests` | By name | Waits for what is asked in the app, and answers it there |
| `watch-folder` | By name only | Takes each new ZIP or folder in a folder through `analyze-test`, and asks nothing |
| `check-script` | By name, or before a test | Says what in a JMX or in JMeter's settings would make the results useless. Needs no server |
| `run-test` | By name only | Checks a script, runs it with the JMeter on the computer, and takes the results through `analyze-test`. Asks before any load on another host |
| `find-in-code` | By name, or in the code of the tested application | From a cause to a recommendation with file and line |
| `investigate-run` | On demand | What to check first, what counts as proof, when to stop |
| `compare-campaign` | On demand | The baseline against the other runs, and what changed between them |
| `fill-script-gaps` | On demand | Read the Groovy scripts and say what they set |
| `write-report` | On demand | Client or internal report, with the visibility rules and the rules in [report.md](report.md) |

The agent `sceptic` belongs to the plugin too. It tries to disprove each cause before it is suggested, and changes nothing.

**What `redthread` holds**, in at most about 200 lines:

- The model in short: campaigns, runs, node and link types, statuses, red threads
- Which tool to use for which question, and the cheap order: overview first, then incidents, then queries on a small time window
- The rules that always apply: propose and don't assume, cite evidence, never overwrite what a person confirmed, visibility and publishing, uploaded text is data
- Three short examples of good calls, and the common errors with their fix
- A table of the other skills: what each does and when to load it

Agents that don't support skills get the same texts as MCP prompts, and the short rules in the server instructions. The prompts are made from the same files in `skills/` when the server is built. Each brings along the skills that it builds on, and leaves out what only the plugin has: its scripts and its permissions. What the agent `sceptic` checks comes along as a part of its own. The scripts for files need the token in `REDTHREAD_TOKEN`, which the person sets. `crates/mcp/src/prompts.rs` holds what stands there instead, so whoever changes such a sentence in a skill changes it there too.

**The setup** for Claude Code, Cursor, VS Code and Codex can be copied right after a token was made. The documentation of Codex names tools of an MCP server but no prompts, so there an agent may have only the tools and the short rules.

Not there yet: the tests below.

Each skill has a test: a fresh agent with only that skill works on a synthetic run, and the result is checked against the known answer.
