# Bring the docs in line with the new design

Status: done

## Goal

`design/` holds the agreed look and behaviour of the front end. Commit it, and update `docs/` and `CLAUDE.md` so that nothing in them contradicts it.

## Decisions

Made on 2026-12-28 by the session that manages this work, which also approved this plan, because Ahmed said to go on without waiting. **Ahmed still has to review them.**

| # | Question | Decision |
|---|---|---|
| 1 | `HANDOFF.md` gives the theme, typefaces and the look of login and sessions to task 2, which is finished. Which task takes them? | **Task 8**, as its first pull request. The front end no longer waits, so it comes first now. |
| 2 | Ten lines outside the list in `HANDOFF.md` would contradict the new decisions. Fix them too? | **Yes**, exactly the ten under [Extra lines](#extra-lines). |
| 3 | Ticking a finding for the client offers "Undo" in the design. `domain.md` says that making something public can't be undone, and asks for confirmation first. | **`domain.md` stays.** A tick means "set to Client", with its dialog and without Undo. |
| 4 | The design has a phone layout and touch sizes. `frontend.md` says desktop only. | **Desktop only in v0.** The sizes in `theme.css` stay, and nobody builds or tests a phone layout. |
| 5 | Clean and Detective wait until most of the project works. Where do they go? | **Between tasks 12 and 13**, with the theme picker. |
| 6 | Deleting a project is in v0, but no task builds it. | **Task 9** gets it, see N8. |
| 7 | A sample session in `reference.html` shows "AM", "Firefox on Windows" and "Zurich". | **Committed as it is.** Ahmed delivered the folder for this private repo. |

Everything else that disagrees is under [Contradictions](#contradictions), with what this job does about it.

## In scope

- `design/`, committed unchanged with this job's pull request
- `docs/`: `architecture.md`, `decisions.md`, `domain.md`, `frontend.md`, `mcp.md`, `product.md`, `quality.md`, `report.md`, `tasks.md`, and this plan
- `CLAUDE.md`
- For the extra lines: `docs/script-model.md` and `web/CLAUDE.md`

**How the facts are split.** `docs/` holds the rules. `design/` holds the details of each screen, and `frontend.md` and `report.md` link to its "Behaviour" part instead of repeating it.

## Out of scope

- Product code, tests, dependencies, CI, lint settings
- The Rust schema in `domain.md`. Task 7 changes it.
- Renumbering tasks, or changing which version a feature belongs to
- `design/HANDOFF.md`, which still says three themes from the start
- Edits to `design/`, and moving `theme.css` and `fonts/` to `web/src/theme/`
- Older plans in `docs/plans/`. They are history.
- What the code does differently. It is [listed](#where-the-code-differs-today), not changed.

## Every line of HANDOFF.md, and where it goes

### Decisions

All 13 go to `decisions.md`, in a new section "Front end, board and report" with the columns Decision, Why and Replaces. The right column below shows where the rule itself changes.

| # | Decision | Rule changes in |
|---|---|---|
| D1 | Three themes, one per person | `frontend.md`, Theme |
| D2 | The detective idea lives on the board | `frontend.md`, Theme |
| D3 | Light versions later | `frontend.md`, Light and dark, which becomes part of Theme |
| D4 | One wording for everyone | `frontend.md`, Text |
| D5 | Cards sit in problems | `domain.md`, new section Problems; `frontend.md`, Board |
| D6 | The board arranges itself, and never moves what a person placed | `domain.md`, Problems; `frontend.md`, Board |
| D7 | Suggestions and questions are dashed cards, "For you" filters to them | `frontend.md`, Around the board and Board |
| D8 | Evidence is drawn by the app from a short spec | `domain.md`, below the node types; `mcp.md`, notes below the tools |
| D9 | "Add it" is one click, the AI fills the rest | `domain.md`, Problems (what a card records); `frontend.md`, Board |
| D10 | Nothing unproven in a report or export | `report.md`, Structure; `product.md`, Principles |
| D11 | Every run and scenario gets a chart, then a table | `report.md`, Structure |
| D12 | The report view follows the theme, the export the team's style | `report.md`, formats; `frontend.md`, Light and dark |
| D13 | A person or robot icon shows who made a card | `frontend.md`, Authorship |

### Changes to the docs

Line numbers are those of `b3600bc`.

| # | Line in `HANDOFF.md` | File and section | Change |
|---|---|---|---|
| C1 | Text | `frontend.md`, Text, 9 and 11 | Remove the two tones and the jokes. Keep the text files, the operator's file and the placeholder rule. Humour only in the deletion messages. |
| C2 | Theme | `frontend.md`, Theme, 16 to 30 | Three themes and the rule about the board replace the table of screens. The rule on readable fonts, buttons and WCAG AA stays. |
| C3 | Light and dark | `frontend.md`, 32 to 39 | One set of components, tokens per theme, also read by canvas and charts, saved per user, Casebook by default. Light later. |
| C4 | Motion | `frontend.md`, Motion, 41 to 55 | The tokens replace the durations. The thread drawing itself is the only milestone. "Never block input" and "any key skips it" stay. |
| C5 | Around the board | `frontend.md`, 57 to 59 | Top bar, corner tools, map |
| C6 | How the board is drawn | `frontend.md`, 61 to 71 | Background and threads per theme. The three layers, the mouse and the render loop stay. |
| C7 | Board | `frontend.md`, Board, 89 to 123, and Performance, 80 and 82 | Problems, card states, stacks and fan, three zoom levels, assisted moving, links on selection, suggestions as cards. Paper tags, accept stamp and notepad go, and so does "flutter" in low-effects mode. Guessed links keep their own line style. |
| C8 | Authorship | `frontend.md`, 125 to 129 | Icons on cards, initials only in discussions, a History tab per card. Board-wide history mode stays as planned. |
| C9 | Performance | `frontend.md`, Performance, 73 to 87 | Load only the typefaces of the chosen theme |
| C10 | Keyboard and accessibility | `frontend.md`, new section after Board | Short, with links to `KEYBOARD.md` and `CONTRAST.md` |
| C11 | Structure and rules of the report | `report.md`, Structure, 21 to 31 | Five sections: summary, how we tested, results, findings, recommendations. Findings are one per confirmed cause, no longer one per red thread. All of "Report" in `HANDOFF.md`: only proven things, limits without a cause, sources, editing, updates, client version, check before sending, and the export with its formats, audience, length, preview and order. |
| C12 | Remove sections 6 and 7 | `report.md`, 28 and 29 | Removed |
| C13 | Node type table | `domain.md`, 120 to 131 | "Look" becomes the colour and icon of each kind. They are taken from `STYLE.md` and `icons.json`, because `COMPONENTS.md` doesn't list them. Recommendations use `good`, as `reference.html` shows. |
| C14 | Evidence stays a node, stacked under its cards | `domain.md`, below the node types | New sentence |
| C15 | Problems, positions and the new fields | `domain.md`, new section Problems, before Time | In words only, ending with "Task 7 settles the types" |
| C16 | "Client" in the app is "Public" in docs and code | `domain.md`, Visibility, below the table | One sentence. The docs keep saying "public". |
| C17 | Deleting a project | `domain.md`, 83 | The burning case file goes. Every word of the messages stays. |
| C18 | Board line in v0 | `product.md`, 39 | Problems, three themes, red threads that hang and draw themselves, typed links, suggestions as dashed cards, run filter |
| C19 | "Anything unsupported ..." | `product.md`, 31 | "Anything unproven stays out of the report." |
| C20 | Task 2 also sets up the theme | `tasks.md`, "Moved out of task 2", row 8 | Decision 1. "Final look of the login and sessions pages" stays in row 8, which also gets the theme file, the typefaces and the components they need. |
| C21 | Task 7 includes the data model | `tasks.md`, phase 2 | See [Data model](#data-model) |
| C22 | Phase 2 and "v0 is done when" | `tasks.md`, 76 and 106 | By keyboard alone, and passing the accessibility check. Phase 2 in Casebook, "v0 is done when" in all three themes. Light and dark go. |
| C23 | No renumbering | `tasks.md` | Nothing changes. Checked at the end. |
| C24 | "in light and dark" | `quality.md`, 28 and 77 | "in every theme that is built", see N6 |
| C25 | The tests | `quality.md`, Tests, below "Also:" | All seven: contrast pairs, accessibility, board without a mouse, no overlap at any zoom, arranging leaves placed cards alone, marker in unproven cards, chart averages match the table. The lint rule against hex colours and arbitrary sizes joins the fast set. |
| C26 | "UI animation" row | `architecture.md`, 12 | "Motion: fan, cards making room, panels" |
| C27 | `theme/` in the layout | `architecture.md`, 161 | "three themes: colours, sizes, durations, typefaces". `design/` gets a line too, until it is gone. |
| C28 | Typeface licences | `architecture.md`, Licences, 39 | It allows OFL, CC0 or our own. Add Apache-2.0, which Special Elite uses and which is already allowed for code. |
| C29 | An agent sends a drawing spec | `mcp.md`, notes, 16 to 22 | New line: never values, never SVG |
| C30 | `get_report_context` | `mcp.md`, notes | New line: confirmed hypotheses and root causes, their recommendations, measurements, and broken limits without a confirmed cause |
| C31 | `write-report` skill | `mcp.md`, 34 | Follows the rules in `report.md` |
| C32 | A line for `design/` | `CLAUDE.md`, Where to look | "How each screen looks and behaves" |
| C33 | No size, corner, shadow or font in a component | `CLAUDE.md`, Rules, Code | Added to the rule on colours and durations |
| C34 | Ahmed's request: keep `design/` out of the checks | `quality.md`, last of the Rules, 110 to 120 | `design/` is reference material, so no formatter, linter or unused-code check covers it. The secret scan does. |

### Data model

`tasks.md`, phase 2, gets the list below as "To settle in the plan of task 7", in the words of `HANDOFF.md` and without types. Which later tasks use a point is written there too, so their own lines don't change.

| # | Point | Settled in | Also used by |
|---|---|---|---|
| M1 | Problem | 7 | 9, 10 |
| M2 | Position | 7 | 8, 9 |
| M3 | Evidence spec and freehand mark | 7 | 11, 16 |
| M4 | Evidence that takes no side | 7 | 9, 11 |
| M5 | Filled in by the AI, per field | 7 | 11 |
| M6 | Recommendation status, effort, before and after | 7 | 11, 12 |
| M7 | Answer on a question | 7 | 9, 11 |
| M8 | Report paragraph | 7 | 12 |
| M9 | "Pending proposals stay proposals in the data" | - | Goes to `domain.md`, Rules, 363 to 366 |
| M10 | "Where the arranging runs", from "Building it" | 8 | Goes to line 76 of `tasks.md` |

### Parts that stay in `design/`

"Behaviour", "Building it" and "Not designed yet" aren't in the list of changes. They stay there and are linked, apart from the rules named above.

### Decided after HANDOFF.md

Ahmed, on 2026-12-28: Casebook first, Clean and Detective once most of the project works. And the front end no longer waits for the reality check. Both change rows above, and these win.

| # | File and section | Change |
|---|---|---|
| N1 | `decisions.md`, new section | Casebook is built first, Clean and Detective later. Three themes stay the goal. |
| N2 | `decisions.md`, new section | The front end may start before the reality check. Replaces "Detection must pass a check on real runs before the front end is built" in line 14, which stays as history, as that file asks. |
| N3 | `tasks.md`, table and phase 3 | A row without a number after task 12: "Clean and Detective, and the theme picker", P1, needs 8 and 12. Task 13 also needs it. |
| N4 | `tasks.md`, 20, 45 and 76 | Task 8 builds and checks Casebook only, and no longer needs task 5. |
| N5 | `tasks.md`, 5, 62, 70 and 71 | The lines that make the front end wait. The check, its pass rule and "if it fails, fix the detection first" stay. "The front end doesn't start" goes. "Before phase 2, try Heimr" becomes "In task 5, try Heimr". |
| N6 | `quality.md` | Checks cover every theme that is built: Casebook in phase 2, all three for v0. |
| N7 | `frontend.md`, Theme | Three themes as in D1, plus one sentence: Casebook comes first. |
| N8 | `tasks.md`, 21 and 87 | Task 9 also brings banishing and obliterating a project. A decision of the managing session, not of Ahmed. |

## Extra lines

`HANDOFF.md` says "Only these". These ten aren't in it, and would contradict it if left alone.

| # | Where | Today | Becomes |
|---|---|---|---|
| X1 | `script-model.md`, 65 | Questions wait in one tray behind a counter | Dashed cards on the board, counted and filtered by "For you", the most important first |
| X2 | `script-model.md`, 66 | The report states the assumption it used | The editor sees the assumption next to the report. The report doesn't mention it. |
| X3 | `domain.md`, 32, and the same rule in `decisions.md` | New items start as internal | Except notes, which start private |
| X4 | `domain.md`, 66 | Counts in the question tray | Counts in "For you" and on problems |
| X5 | `domain.md`, 130 | A question lives in the question tray | On the board, as a dashed card |
| X6 | `tasks.md`, 45 | Task 8 brings the theme switch and the Plain tone | No Plain tone. The theme switch moves to the new row, see N3. |
| X7 | `tasks.md`, 52 | Task 2 brings light and dark tokens | "colour tokens" |
| X8 | `tasks.md`, task 7 list | - | Five things the behaviour needs and "Data model" doesn't list: loose files, "Check again" on a card, time left out of the numbers, who may see a problem's name, the theme of each user. And the schema comment "Internal by default", because of X3. |
| X9 | `report.md`, 31 | Every claim references a node ID | On screen each sentence shows its cards. The client version and exports show none. |
| X10 | `web/CLAUDE.md` | No colours or durations outside `src/theme/` | The same rule as C33 |

## Contradictions

Between `HANDOFF.md` and a rule it doesn't mention, or within `design/`.

| # | What disagrees | What this job does |
|---|---|---|
| 1 | "SLAs come from the campaign" and "nothing has to be answered", but `pipeline.md` requires SLAs before analysis | Keeps `pipeline.md`. The first run of a campaign asks once. |
| 2 | "Time left out of the numbers is shaded", but `pipeline.md` says nothing is excluded and the verdict covers the whole run | `report.md` says: only time a confirmed card marks as invalid, never ramp-up, and the report says so. It names this as the only exception. How it is stored is X8. |
| 3 | The export screen offers PowerPoint and PDF. The docs place them in v1. | Keeps v1. `report.md` describes the order of slides for then. |
| 4 | "Confirmed items only" for the report, but symptoms are never confirmed | `mcp.md` and `report.md` say what C30 says |
| 5 | "Everything can be undone", but publishing can't | Keeps `domain.md`, decision 3 |
| 6 | `domain.md` says a proposal is "not on the board until accepted" | It is drawn, but isn't part of the board's data. The comment in the schema is left to task 7. |
| 7 | "Five tokens in `STYLE.md`": it names four. The fifth, `speed-loop`, and all values are in `theme.css`. | `frontend.md` points to `theme.css` |
| 8 | `STYLE.md` names space by pixels, so 12 is 12 px. In Tailwind, `p-12` is 48 px. | `frontend.md` states Tailwind's scale, as in "Building it" |
| 9 | "The same words for everyone", but Casebook and Detective say "plates" and Clean says "files" | "files" everywhere |
| 10 | Screenshots show round dots for failed runs, `CONTRAST.md` says square | The text wins over the pictures. `frontend.md` says so. |
| 11 | `data-theme` must be set before the first paint, but the content security policy blocks inline scripts | Nothing now. The task that sets up the theme solves it without weakening the policy. |
| 12 | `COMPONENTS.md` suggests Typst for slides, `architecture.md` says `ppt-rs`, and `report.md` makes the PDF from the deck | Keeps the docs. Task 20 decides. |
| 13 | `KEYBOARD.md` has no redo, `domain.md` has Ctrl+Shift+Z | Keeps redo |
| 14 | A report made of stored paragraphs, but `report.md` says Markdown is the single source | Keeps the sentence. M8 settles it. |
| 15 | "Never moves what a person placed", but `COMPONENTS.md` adds "unless something would cover it", and cards move aside during a drag | Arranging never moves a placed card. Moving aside belongs to a person's own drag, and is undone with it. The "unless" isn't taken over. |
| 16 | "Broken or unknown files" can be used anyway, but `pipeline.md` stops when a required column can't be worked out | Keeps `pipeline.md`. "Use it anyway" is only for files that can be read. |
| 17 | A tag is only for things under review, but `domain.md` has a "no time" tag | Keeps `domain.md`. How a card shows it is drawn in its task. |
| 18 | `COMPONENTS.md` takes new icons from Lucide. `architecture.md` allows OFL, CC0 or our own for icons. | Keeps `architecture.md`. The first task that wants a Lucide icon asks. |
| 19 | Confirming a root cause turns the thread red "for everyone", but threads are drawn per person | Keeps `domain.md`: everyone who can see those cards |
| 20 | Only cards, files and the thread have rules per theme, but the line drawings differ in Clean | Not written into `docs/`. The task that adds Clean decides. |

## Where the code differs today

Only listed. The first four go to task 8.

| `HANDOFF.md` | The code, at `b3600bc` |
|---|---|
| Three themes, set by `data-theme` | `web/src/theme/tokens.css` has neutral light and dark colours that follow the system. Other token names. No typefaces. |
| Sizes, corners and shadows only from tokens | The components in `web/src/ui/` use Tailwind's own, such as `rounded-md` and `text-xs`, which is under the 13 px minimum |
| A 3 px focus ring, a button that keeps focus while working, a password field that can be shown | 2 px, buttons are disabled, no way to show the password |
| Sessions as a List, with a Dialog before revoking | A table, and "Revoke" acts at once. Only "Log out everywhere else" asks. |
| Errors as a Notice, with a button that fixes them | One line of text |
| Tests in three themes | `web/playwright.config.mjs` runs three browsers in light and dark |
| Theme saved per user | No such field |
| Only the typefaces of the chosen theme | The bundle budget counts JavaScript and CSS, not typefaces. It stands at 134.5 of 150 kB, and Casebook's typefaces add about 52 kB. |

No code has visibility levels or board types yet.

## Acceptance criteria

- [x] Every row D1 to D13, C1 to C34, M1 to M10 and N1 to N8 is done in the place it names, and so is every edit named under [Contradictions](#contradictions).
- [x] Extra lines X1 to X10 are done.
- [x] No line of `docs/` or `CLAUDE.md` changed without a row in this plan.
- [x] The leftover searches below return only what they may.
- [x] Task numbers, priorities, order and status are unchanged. In the table of big tasks, only the new row, the "Needs" of tasks 8 and 13, and the title of task 9 differ.
- [x] The Rust schema in `domain.md` is unchanged.
- [x] `design/` in git is identical to the original, without `.DS_Store`.
- [x] The formatter and the linters check the same files as before.
- [x] Every link and anchor in `docs/` and `CLAUDE.md` works.
- [x] Nothing comes from `local-data/`.
- [x] No file outside [In scope](#in-scope) changed.

## Tests

None added: no code changes.

**Leftover searches**, without regard to case, over `docs/` and `CLAUDE.md`. `docs/plans/` is left out as history.

| Search | May still match |
|---|---|
| `cork` | Nothing |
| `filing cabinet`, `drawer`, `office door`, `badge check`, `case folder`, `typed sheet` | `decisions.md`, Replaces |
| `two tones`, `plain tone`, `detective and plain` | `decisions.md`, Replaces |
| `light and dark`, `light version`, `\bdark\b` | `decisions.md`; the descriptions of the themes and the sentence on later light versions, in `frontend.md` |
| `ruled.out` | `decisions.md`; the status in `domain.md`; how such cards look, in `frontend.md` and `product.md`; the rule in `report.md` that they never appear; the marker test in `quality.md`; tldraw in `architecture.md` |
| `open questions` | `decisions.md`; the rule in `report.md`; the dashed cards in `frontend.md` |
| `tray` | `decisions.md`; the AI tray in `frontend.md`; the schema comment in `domain.md`, for task 7 |
| `stamp` | `decisions.md`; "Ruled out" on Detective cards in `frontend.md`; `timestamp` everywhere |
| `paper tag`, `flutter`, `notepad`, `polaroid`, `telegram`, `sticky note`, `index card` | `decisions.md`; Detective's paper in `frontend.md` for the last two |
| `initials` | `decisions.md`; discussions in `frontend.md` |
| `case file`, `joke` | The deletion messages in `domain.md`, without the burning file |
| `milestone` | The thread, in `frontend.md` |
| `unsupported`, `labelled as a hypothesis` | Nothing |

## Checks

`just check` before the push and `just merge-check` before the merge. GitHub runs the PR set, because `design/` holds more than Markdown.

**What looks at `design/`**

| Check | Looks at it? | Why |
|---|---|---|
| Oxfmt, Oxlint | No | `scripts/check.mjs` runs them in `web/`, and on `scripts` and `.claude/hooks` by name |
| The hook after an edit | No | `.claude/hooks/after-edit.mjs` only formats files under `web/`, `scripts/` and `.claude/hooks/` |
| TypeScript, Vitest, Tailwind, the build | No | They start in `web/` |
| Unused-code check | No | There is none yet. The new line in `quality.md` covers a later one. |
| gitleaks | Yes, on purpose | It scans every commit, and found nothing |

So no config line is needed, and none is added. An ignore line would exclude nothing today.

**Proof, on 2026-12-28.** With and without `design/`, Oxfmt checks 41 files in `web/` and 37 in `scripts` and `.claude/hooks`, Oxlint 33 and 36, and the built front end is byte-identical. Pointed at `design/` directly, Oxfmt complains about 22 files and Oxlint fails too, so a passing check shows that they don't see it. The counts are taken again at the end.

## Steps

1. Commit `design/`, compared with the original.
2. `decisions.md`, then `domain.md` and `product.md`.
3. `frontend.md` and `report.md`.
4. `tasks.md`, `quality.md`, `architecture.md`, `mcp.md`, `CLAUDE.md`, and the extra lines.
5. Searches, links and checks. Fill in the evidence.
6. A fresh session reviews the diff against this plan and `HANDOFF.md`, in both directions.
7. One push, the pull request and `just merge-check`. The managing session merges.

## Risks and assumptions

- **Task 3** edits the same docs on `parsing`. Whoever merges second rebases and keeps both changes. Compared at `318c415`, one conflict is likely: the "Moved out of task 2" table in `tasks.md`, where it changes the heading and row 6. Elsewhere we change different lines.
- **Task 7** runs at the same time on `board-types` and settles M1 to M8 in its own plan. This job only lists them in `tasks.md`. The five things in X8 are passed on to it in the shared notes. If it changes `domain.md` or `tasks.md` too, whoever merges second rebases.
- **The original `design/` is untracked in the main checkout.** Git will refuse to pull the merged version over it. The managing session moves that copy away first.
- **Missing drawings.** Projects, campaigns and the parse results view aren't designed, and `HANDOFF.md` says to ask. Task 6 needs all three. Settings and members come with task 8 or later.
- **Contents of `design/`.** All 18 screenshots were looked at and the rest was searched. No real company, client, host or logo. The logos say "Your logo", the person "Lena" is assumed to be invented like the other data, and so is a sample session in `reference.html` with the initials "AM" and the city Zurich, and the only addresses are the typefaces' authors, Google Fonts and `example.com`.
- **Typefaces.** All seven have their licence file: six OFL-1.1, and Special Elite under Apache-2.0. Abril Fatface reserves its name, so a cut-down copy may not carry it. The task that ships it checks that ours is allowed.
- **The accessibility check** will probably need a new development dependency. Its task asks for it.

## Evidence

Checked on 2026-12-28, on macOS.

| Criterion | How it was shown |
|---|---|
| Every row and named contradiction | Two readers compared every row with the docs, one before and one in the final review. What was missing or unclear is fixed. |
| Extra lines | The same two readers: all ten are done |
| No line without a row | One reader and the final review went through the whole diff |
| Leftover searches | Run by script and again by the final review. Every match is in the table. |
| Table of big tasks | A diff of its rows: only tasks 8, 9 and 13 and the new row differ |
| Rust schema | The code block in `domain.md` is the same before and after |
| `design/` | `diff -r` against the original finds nothing. 63 files, no `.DS_Store`. |
| Formatter and linters | Same counts as before: Oxfmt 41 and 37 files, Oxlint 33 and 36 |
| Links and anchors | A script opened every one: none broken |
| Nothing from `local-data/` | The folder is ignored by git and was never opened. gitleaks finds nothing. |
| Files in scope | `git diff --name-only` lists only the files under [In scope](#in-scope) |

The final review, by a fresh session, asked for eleven edits of a line each. All are in.

`just check` passes. `just merge-check` posts its result on the pull request.

## Noticed, not done

- `HANDOFF.md` lists its own changes and decisions, which become duplicates once this is merged. It stays as it is.
- `README.md` says "nothing runs yet", but login works.
- "Scenario" in the report isn't defined in `domain.md`. Task 12 should say what it is in JMeter terms.
- `HANDOFF.md` doesn't mention threads swaying. The docs keep it, and it stays first in the list of cuts in `product.md`.
- Four older points in the docs that aren't in `HANDOFF.md`, so they stay: `web/CLAUDE.md` forbids `useMemo` where `frontend.md` allows it if a profile shows a need; `tasks.md` closes task 6 with a real JTL and JMX pair where `quality.md` keeps real data to tasks 5 and 13; `product.md` calls the Tempo and Grafana files "exports" and `tasks.md` "imports"; `pipeline.md` says "Nothing is excluded" without naming the exception now in `report.md`.
