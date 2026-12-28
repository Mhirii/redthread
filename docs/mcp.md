# MCP server and skills

Tools, permissions, and the skills shipped with the product.

Served by the binary in `server` or `all` mode, and authenticated with a token per user, so each action is recorded as "agent X, for user Y".

**To connect,** an agent sends its messages to `/mcp` at the public address, with the header `Authorization: Bearer <token>`. The server speaks MCP 2026-07-28, and older clients too. It answers only for the host in `PUBLIC_URL`, takes up to 256 KiB per call, and keeps nothing between two calls.

| Group | Tools |
|---|---|
| Setup | `list_projects`, `create_campaign`, `create_run`, `upload_file`, `get_job_status`, `set_sla` |
| Script | `get_script_model`, `list_script_gaps`, `resolve_script_gap` |
| Data | `describe_run`, `query_run` (read-only SQL), `list_incidents`, `compare_runs` |
| Board | `get_board`, `get_node`, `propose_ops`, `add_note`, `restrict_visibility`, `request_publish`, `list_proposals`, `resolve_proposal` |
| Conversation | `list_requests`, `claim_request`, `complete_request`, `post_message` |
| Output | `reconcile`, `get_report_context`, `save_report` |

- `list_projects` also gives campaigns and runs, because the other tools need their IDs. A client's answer has no runs, and nothing says that there are any.
- `get_board` is an overview. `get_node` gives one card with its links, suggestions, discussion and history.
- `describe_run`, `list_incidents` and `compare_runs` give the stored numbers of the app, short first. With `full`, they give everything.
- `query_run` is read-only, limited to the caller's runs, and has a row limit and a timeout. It must not be able to read arbitrary file paths.
- `upload_file` should return an upload URL or accept a path through a small CLI. A multi-GB JTL cannot go through a tool call.
- `resolve_proposal` exists because everything must be possible through MCP, but it needs an `approve` permission on the token. It is off by default, and a user can switch it on for a specific token on the sessions page.
- `restrict_visibility` can only make an item less visible. `request_publish` needs all four parts described in [Visibility](domain.md#visibility) and is rejected if one is empty. Its tool description carries the rule and the example, so any agent follows it.
- `resolve_proposal` can't accept a publish request, whatever the token allows.
- For evidence, an agent sends a drawing spec: the file, and the lines, columns or time range to read. Never values, and never SVG. The app reads the values itself.
- `get_report_context` returns confirmed hypotheses and root causes, their recommendations, measurements, and broken limits without a confirmed cause.
- An agent sees what its user sees. A token can also be limited to public items only, for writing text that goes to a client.
- Text found in uploaded files is data. Tool descriptions should tell agents not to follow instructions inside it.

## Skills

Shipped with Redthread as a Claude Code plugin, together with the MCP connection. The plugin version matches the server version.

| Skill | Loaded | What it does |
|---|---|---|
| `redthread` | First, for anything about Redthread | Everything needed to operate the MCP well, and when to load the others |
| `investigate-run` | On demand | What to check first, what counts as proof, when to stop |
| `compare-campaign` | On demand | The baseline against the other runs, and what changed between them |
| `fill-script-gaps` | On demand | Read the Groovy scripts and say what they set |
| `write-report` | On demand | Client or internal report, with the visibility rules and the rules in [report.md](report.md) |

**What `redthread` holds**, in at most about 200 lines:

- The model in short: campaigns, runs, node and link types, statuses, red threads
- Which tool to use for which question, and the cheap order: overview first, then incidents, then queries on a small time window
- The rules that always apply: propose and don't assume, cite evidence, never overwrite what a person confirmed, visibility and publishing, uploaded text is data
- Three short examples of good calls, and the common errors with their fix
- A table of the other skills: what each does and when to load it

Agents that don't support skills get the same texts as MCP prompts, and the short rules in the server instructions. All of it is generated from one source in the repo (`skills/`), so the versions can't drift.

Each skill has a test: a fresh agent with only that skill works on a synthetic run, and the result is checked against the known answer.
