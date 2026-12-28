# 4. Script model: variables, dependencies, self-check

Status: approved

## Goal

Work out from the JMX which request needs a value from which earlier one, and use the JTL to check it. Whatever the code can't work out is listed as a gap, never ignored.

## Decisions

The managing session approved all four as recommended on the night of 2026-12-28, as Ahmed had asked it to decide while he slept. They are his to review.

1. **The JTL check is kept per run, not on the dependency.** `domain.md` puts `jtl_check` on `Dependency`, which belongs to a JMX. But two runs with the same JMX share it, and each has its own JTL. Recommended: a `DependencyCheck` per run, holding the counts.
2. **"Same iteration" gets one exception.** `script-model.md` links a failure to an earlier one only within an iteration. A login in a Once Only Controller runs once, and its token serves every later iteration. Recommended: when a request sits in a controller that doesn't run it every time (Once Only, If and similar), its last run in the thread counts, even from an earlier iteration.
3. **When the JTL agrees.** The docs say to compare two failure rates, not where the line is. Recommended: the [table below](#self-check), with 5 as the fewest cases, half as the limit, and twice as the difference. Each number sits in one place in the code.
4. **Scripts read variables too.** The docs only name `vars.put`. A script that builds `authHeader` from `vars.get("token")` would break the chain from the login to every request. Recommended: recognise `vars.get("name")` the same way, marked as guessed.

## In scope

| Area | What | Where |
|---|---|---|
| Types | `Dependency`, `DependencyId`, `Provenance`, `JtlCheck`, `DependencyCheck`, `Skipped`, `ScriptGap` | `crates/core/src/`, next to `ScriptElement` |
| Variables | [What each request sets and reads](#variables) | `crates/script` |
| Dependencies | [Who needs whom](#dependencies), and what fails or never runs when a request fails | `crates/script` |
| Scripts | [Simple uses of `vars`](#scripts-and-gaps) are recognised, the rest become gaps | `crates/script` |
| Iterations | [Worked out from the order of rows](#iterations) in each thread | `crates/script` |
| Self-check | [Counts, and what they say](#self-check). Skipped requests are counted. | `crates/script` |
| Test data | [What `testgen` needs](#what-testgen-needs) | `crates/testgen` |
| Benchmark | Time of the self-check on the benchmark JTL, in `just merge-check`, warning only | `scripts/`, `crates/script/examples/` |
| Docs | The [fixes below](#docs-to-fix) | `docs/` |

No new dependency. `sha2`, for the hash of a script, is already in the repo and becomes a dependency of `script`.

### Checked in JMeter

Small made-up scripts were run in JMeter 5.6.3 on 2026-12-28, outside the repo. The rules below rest on it.

| Question | Answer |
|---|---|
| Do extractors and scripts attached to a request run when it fails? | Yes, before and after it |
| An extractor finds nothing and has a default value | The variable gets the default |
| It finds nothing and has no default | Regex, Boundary and CSS **keep the old value**. JSON, JMESPath and both XPath kinds empty it. So do the first three when "Use empty default value" is ticked. |
| An extractor on a controller | Runs after every request under it, so a later one can overwrite the value |
| Several managers apply to one request. Which one counts? | Header Managers add up, and the closest one with a name wins. HTTP Request Defaults fill what is empty, the closest first. Of Cookie and Authorization Managers, only the **outermost** is used. |
| Do variables outlive an iteration? | Yes, until the thread ends |
| Are they shared between thread groups? | No |
| "Start next loop" after an error | The rest of the iteration never runs. A Once Only Controller runs again if its own request failed, and only then. |

### Variables

**Set by a request**

- Regex, JSON, Boundary, XPath, XPath2, CSS and JMESPath extractors, including the names they derive: `ids_1`, `ids_matchNr`, `ids_g1`. One JSON extractor can set several.
- `vars.put("name", ...)` in a script sampler, or in a script that runs after a request.

**Set without a request, so no dependency**

- CSV Data Set, User Defined Variables, User Parameters, Counter, Random Variable, and functions that store their result, such as `${__Random(1,9,x)}`.

**Read by a request:** every `${name}` in its URL, headers and body, also inside a function or another variable.

- The URL includes HTTP Request Defaults. Headers include Header, Cookie and Authorization Managers. When several apply, they combine as in JMeter.
- For other kinds of sampler, every property counts, except the name and the comment.
- `vars.get("name")` in its own script, or in a script that runs before it.

**Which elements apply:** JMeter's scope. Something placed under a request applies to that request. Anywhere else, it applies to every request under the same parent. A module or an include counts where it is used, not where it is written. Disabled elements never count.

### Dependencies

For each variable a request reads, walk back through its thread group to the requests that set it.

- **The nearest one that always runs and always replaces the value ends the walk.** One that may not run, or that can leave the old value, doesn't hide the ones before it. So one read can give several dependencies.
- **Later in the script** counts only when a loop inside the thread group holds both. The thread group's own loop doesn't count. Otherwise the value comes from the iteration before, and there is no dependency.
- **Passed on by a script:** login sets `token`, a script makes `authHeader` from it, and requests using `authHeader` depend on the login.
- **Passed on by a ForEach Controller:** its variable stands for the list it goes through, so requests inside depend on the request that found the list.
- **No source found:** the variable and its reader are listed.

`affected_by(request)` then gives every request and user action that depends on it, directly or through others. It says for each whether it **fails** or **never runs**, from the thread group's action after an error.

A dependency's ID comes from the JMX, both elements and the variable, so parsing twice gives the same one.

### Scripts and gaps

Covers JSR223, BeanShell and BSF elements, and functions such as `${__groovy(...)}`.

- `vars.put` and `vars.get` with a plain text as name are recognised, outside comments. What they give is marked `Pattern`, which means guessed.
- `vars.remove` with a plain text as name, and calls that touch no variable, such as `vars.getIteration()`, change nothing and don't make a gap.
- A script that uses `vars` in any other way is a gap: a name put together at run time, `vars` handed to something else, or all variables at once. What was recognised in it is kept.
- A script in a separate file is a gap too, without content.
- A script that never touches variables is not a gap, because there is nothing to find out.
- A gap holds the element it belongs to, a hash and the script, with credentials already removed by `ingest`. A script above a thread group gives a gap for each group. The text stops at 64 kB, and the hash covers all of it.

### Iterations

The JTL has none, so they come from the order of rows in each thread.

- A row whose element comes at or before the previous one in the script starts a new iteration.
- When the thread group starts the next loop after an error, the row after a failed one starts a new iteration too. Without this, an iteration cut short would swallow the next one when that starts further down, after an If that didn't run its requests.
- Except inside a loop that holds both, other than the thread group's own. There it is a repeat, up to the number of loops when the JMX gives it.
- Except in a controller that mixes the order (Random Order, Random, Interleave), where only an element already seen counts.
- Rows of transaction controllers are ignored here and take the iteration of their requests. Unmatched rows are ignored. Guessed rows count like matched ones.

**Limit:** two iterations look like one when nothing in the rows shows where the first ends. That happens when a loop of unknown length is the whole script, or when the requests at the start of an iteration don't run because of an If or similar.

### Self-check

For each dependency from A to B, each run of B is a case. It goes with the last run of A before it, in the same thread and iteration (decision 2). A case is left out when:

- something else replaced the variable in between
- A failed, but its extractor keeps the old value and there was one

| Cases | Result |
|---|---|
| Fewer than 5 after a failure of A, or none after a success | Not tested |
| B fails in less than half the cases after A fails | Contradicted |
| In at least half, and at least twice as often as after A succeeds | Consistent |
| In at least half, but nearly as often after A succeeds | Not tested. B fails anyway, so it shows nothing. |

- The counts are kept with the result: "failed 38 of 38 times after a failure, 2 of 410 otherwise".
- A guessed dependency stops being a guess once it is consistent. One function in `core` says so for everyone.
- Without the thread column nothing can be checked, and that is reported as such.
- With several JTLs in a run, each is checked alone and the counts are added, because two injectors can use the same thread names.

**Skipped requests.** When A fails and the thread group doesn't continue, each request and user action that depends on A and has no row left in that iteration counts as skipped, with A as the reason.

- Not counted: requests in a controller that may not run them, because nobody can know, and requests that `subresults=false` keeps out of the JTL.
- "Stop thread" and "stop test" count the same way, for the iteration they cut short.

## What later tasks need from here

| Task | Uses |
|---|---|
| 5, incidents and cascades | The iteration of each row, A's last run for each failure of B, `affected_by`, and the skipped counts. Attribution, the outage rule and the rate without consequences are built there. |
| 6, parse results | Dependencies with their check, gaps, variables without a source |
| 10, cascades on the board | `DependencyId`, which `Consequence` already holds |
| 11, script gaps | The gap with its hash, to store answers by. The code that turns "sets" and "reads" into dependencies takes them from anywhere, so an answer goes in the same way. `Provenance` already has `Ai` and `Human`. |

**Needed from task 3's matching:** the script tree must keep extractors, managers and scripts in place after modules and includes are followed. It keeps only thread groups, controllers and requests, so `crates/script/src/structure.rs` is extended here.

## Out of scope

| Requirement | Done in |
|---|---|
| Finding cascades, incidents, SLA rates with and without consequences | Task 5, on the board in 10 |
| Running on the real files | Task 5. `quality.md` allows only tasks 3, 5 and 13. |
| Storing the model, the parsing job, showing any of it | Task 6 |
| Answers to gaps, their cache, the queue, asking a person | Task 11 |

### Every line of the docs

Each line of [script-model.md](../script-model.md), in order.

| Line | Where |
|---|---|
| **Structure**, all of it | 3 |
| **Dependencies** | |
| Which variables a request sets, seven kinds of extractor | 4 |
| Which variables it reads | 4 |
| What depends on it, and what fails with it | 4 |
| Extractors apply by scope | 4 |
| CSV and User Defined Variables give no dependency | 4 |
| Action after an error: dependent requests are skipped, not healthy | Read from the JMX in 3, counted in 4, used in results in 5, shown in 6 and 10 |
| **Cascade failures** | |
| One symptom, the others under it | 5, on the board in 10 |
| Same thread, same iteration, along a dependency | 5, with what 4 gives |
| Iteration from the order of rows | 4 |
| Unrelated failures at the same time are an outage | 5 |
| SLA rates use every failure, the other rate next to it | 5, shown in 10 |
| **Self-check** | |
| Compare B after A fails and after A succeeds | 4 |
| Consistent, contradicted, not tested | 4 |
| Contradicted is shown | 6 |
| **AI step** | |
| Simple `vars.put` by pattern, marked as guessed | 4 |
| Anything else becomes a gap | 4 |
| The AI sees only that script and its neighbours | 11, built-in AI in 21 |
| AI answers are guesses with their own line style | 11 for the answers, 6 for the line |
| ... until the JTL check or a person confirms them | 4 for the JTL. For a person, see [Noticed](#noticed-not-done). |
| Cache answers by hash | Hash in 4, cache in 11 |
| Gaps wait in the MCP queue | 11 |
| **Asking the user** | |
| 1. Guess, mark it, easy to correct | Marked in 4. Correcting: see [Noticed](#noticed-not-done). |
| 2. Ask only if the answer changes the result | 11 |
| 3. AI before the user | 11 and 21 |
| 4. Questions are dashed cards, sorted | Drawn in 8, asked in 11 |
| 5. Unanswered questions never block, and the editor sees the assumption | 11, next to the report in 12 |
| Missing CSV timezone | 15 |

Elsewhere: "script model from the JMX" in the ingest list of `pipeline.md` is completed here. So is the trap "skipped requests counted as healthy", as far as counting goes. Of what task 3's plan left to this task, nothing is missing: variables, extractors, dependencies, self-check, iterations, script gaps.

### Not in the docs

Small things the rules need to be right:

- **Extractors that keep the old value** are left out of the check. Otherwise a correct dependency would show as contradicted.
- **ForEach Controllers** pass a dependency on.
- **Variables without a source** are listed. They show where the model may be incomplete, and which gaps matter.
- **At most 100,000 dependencies.** A made-up script could give billions. Past the limit, parsing goes on and says how many reads were left out. The text of a gap stops at 64 kB for the same reason.

## Acceptance criteria

- [ ] For the login cascade, the dependencies are exactly the ones written by hand: the token to 5 requests, the order number to 1, the cart reference to 1 as guessed.
- [ ] For the script run in JMeter, they are exactly the ones written by hand, covering every kind of extractor and every rule in [Variables](#variables) and [Dependencies](#dependencies).
- [ ] CSV and User Defined Variables, and anything set in another thread group, never give a dependency.
- [ ] `affected_by` the login gives those 5 requests and their 2 user actions, as failing, or as never running when the thread group starts the next loop.
- [ ] Every request in both scenarios and in the JMeter file gets its true iteration.
- [ ] Login cascade: every dependency on the token is consistent. Clean run: every dependency is not tested.
- [ ] A request that doesn't really need its token shows as contradicted, and only that one.
- [ ] A login that keeps the old token gives no contradicted dependency.
- [ ] When the thread group starts the next loop, the skipped count of each request and user action that depends on the login equals what the generator skipped.
- [ ] The counts for a run split into two JTLs equal the sum of both.
- [ ] Each use of `vars` in the hand-written list of scripts is recognised or a gap, as listed. The same script gives the same hash in two JMX files.
- [ ] No planted secret from `testgen` is in a gap.
- [ ] Parsing the same JMX twice gives the same IDs.
- [ ] A JMX made to give a huge number of dependencies stops at the limit in under 10 seconds, and says how many reads were left out.
- [ ] Peak memory of the self-check on a 2 GB JTL is at most 20% above that on a 200 MB one.
- [ ] `just merge-check` shows the time of the self-check.

## Tests

| Test | What it proves |
|---|---|
| Script run in JMeter | Our idea of variables, scope and iterations is JMeter's. The labels hold the iteration and the values, so JMeter itself gives the truth. |
| Login cascade and clean run | The known answer on the main scenario |
| The three changed runs below | Contradicted, kept old value, and skipped |
| Table of small scripts, one per rule | Each scope, hiding, loop, pass-on and "no source" rule, and what must give nothing |
| Table of uses of `vars` | Recognised or gap: comments, both quotes, `"id_$i"`, `vars` handed on, a separate file, functions |
| Table of counts | Every line of the self-check table, on both sides of each limit |
| Planted secrets | None in a gap |
| Property tests | Any text or tree gives a result, never a crash. Iterations never go down. Cases never exceed the rows of B. |
| One small case each | Same IDs when parsed twice, a run split into two JTLs, no thread column, "stop thread", and a script longer than 64 kB whose end changes the hash |
| Size | The limit on dependencies and the count of reads left out, and memory |

Expected values are written by hand from the description of the script, not copied from the code's output.

### What `testgen` needs

The two existing scenarios and their expected results don't change by a byte.

| Addition | For |
|---|---|
| `samples/dependencies.jmx`, and the JTL that JMeter 5.6.3 writes from it against a small local server. Same rules as the files from task 3: never edited, and searched for this machine's name, the user name and local paths. | Its loop count is written out and checked, and each run has a time limit. Real behaviour: every kind of extractor, with a default, with an empty one and without, on a request and on a controller. Once Only, If, Loop, ForEach, Random Order, a module, two thread groups, a value passed on by a script. |
| The list of its dependencies, written by hand | The answer key |
| Changes to the login cascade, as options and not as new scenarios: start the next loop after an error; `GET /api/me` answers without a token; the token comes from a Regex extractor without a default | Skipped, contradicted, kept old value |
| The true iteration of each row, and what was skipped, given by the generator | Checked row by row and count by count |
| A script made to give too many dependencies | The limit |

The general outage scenario comes with cascades, in task 5.

## Checks

The fast set, the PR set and `just merge-check` from [quality.md](../quality.md#quality-gates). The benchmark of the self-check joins the heavy set, on its own.

## Steps

Steps 1 to 5 start on task 3's branch. Steps 6 and 7 wait until it is final. One pull request.

| # | Step |
|---|---|
| 1 | Read how matching came out in task 3. **Stop if the script tree lacks what is needed and can't be extended simply.** |
| 2 | Types in `core` |
| 3 | `testgen`: the options, the truth, the JMeter script and its JTL. The list of expected dependencies is written before any code that finds them. |
| 4 | Variables and scope |
| 5 | Scripts and gaps |
| 6 | Dependencies and `affected_by` |
| 7 | Iterations, self-check, skipped |
| 8 | Property tests, limits, memory, benchmark |
| 9 | Docs and evidence |
| 10 | Bug hunt, code review by a fresh session, QA, `just merge-check`, pull request |

## Risks and assumptions

- **A contradicted dependency can still be real.** A login can fail on a slow answer and still give a valid token. That is why the counts are shown with the result.
- **A dependency can look consistent by accident**, when everything fails at once. The check alone doesn't prove a cause. The outage rule in task 5 covers it.
- **A script's name for `vars`** is taken literally. `def v = vars` makes it a gap.
- **Plugin controllers** we don't know are treated as "may not run".
- **`core` gets types from tasks 3 and 7 too.** The overlap is the list of IDs and exports. `DependencyId` already exists on task 7's branch, so whoever merges second drops theirs.

### Docs to fix

| Where | Fix |
|---|---|
| `script-model.md` | The rules above in short: what JMeter does, what is a gap, iterations, the self-check table, decisions 2 to 4 |
| `domain.md` | Decision 1, and the new types. Task 7 shortens the schema, so this follows whatever form it has then. |
| `decisions.md` | Decisions 1 to 4 |
| `tasks.md` | Status |

## Evidence

Filled in at the end.

## Noticed, not done

- **A login that only sets a cookie is invisible.** With a Cookie Manager, later requests need the login without naming any variable, so no dependency is found and its cascade isn't stacked. The same goes for JMeter properties (`props.put`, `${__P(...)}`), the only way to pass a token between thread groups. The docs only speak of variables. The reality check in task 5 will show whether it matters.
- **No task lets a person correct a guess**, though `script-model.md` wants it to be easy. Task 6 shows the matches and dependencies, so it could go there.
- **Controllers read variables too.** `If ${loggedIn}` makes requests disappear when the login fails, without any error.
- **Requests that don't depend on the failed one** also never run when the next loop starts. The docs only ask to count the dependent ones.
- **The Result Status Action Handler** can change the action after an error for part of a script. The docs only name the thread group's setting.
- **JMeter 5.6.3 loses the arguments of inner HTTP Request Defaults** after a few iterations when outer ones exist too. We count them as sent, as the script says.
- **Other ways to set a variable from a request**, such as a JDBC Request, `${__regexFunction}` and plugins. Their variables are listed as without a source.
- **Assertions that read a variable** make a request fail when it is missing. The docs only name URL, headers and body.

## Review of steps 1 to 5

By a fresh Opus on `1499712..6ced773`, 2026-12-28. Everything below was measured or run, except where it says so. **Nothing is fixed yet**, and I haven't checked the findings myself.

Findings 1 to 3 and 13 need changes in `crates/ingest`, which this plan doesn't list.

**Secrets that reach a gap or a variable name**

| # | What | Fix |
|---|---|---|
| 1 | `ingest` leaves a `${...}` that isn't a function call untouched. In `${DB_PASSWORD:-value}` the value becomes a variable name. In code, `"${vars.get('pwd') ?: 'value'}"` puts it in a gap. (`secrets/text.rs:629`, `script/src/text.rs:113`) | Keep only a plain name as it is, and clean the rest as code. In `script`, refuse names with quotes, `:`, `=` or spaces. |
| 2 | `ingest` and `script` disagree on where `${__groovy(...)}` ends: a lone `"{"`, `"\}"`, or a call that doesn't end in `)}` (`secrets/text.rs:596`, `names.rs:54`) | One shared function with JMeter's rule, see 9. Clean the unescaped code again before it is kept. |
| 3 | The code cleaner misses `$/value/$`, a slashy text returned by `password()`, JavaScript's backquotes, a number after a secret name, and `#` comments (`secrets/code.rs:80`) | Add them |
| 4 | `query` on a JSR223 element is cleaned as text and read as code (`uses.rs:522`) | `query` only for BeanShell and BSF |

**Scripts made to use up memory or time**

| # | What | Fix |
|---|---|---|
| 5 | Copies that no limit counts: `Scope.variable` for each JSON name (1 MB file, over 3 GB), CSV names under modules (128 kB file, 2.4 GB), and `from` (`uses.rs:253`, `:300`, `:628`) | Share one `Arc`, and count before building |
| 6 | The text of a request, script or controller is read again for each place a module runs it: 1 MB × 1,000 took 6.4 s. The hash of a file name too. (`uses.rs:265`, `:329`, `:357`, `:384`) | Cache by element, as `part()` does |
| 7 | `/*` inside `${...}` is quadratic: 500 kB took 18.6 s (`code.rs:258`) | `look` for comments, and add the case to the test |
| 8 | Loops that `MOST_LOOKS` doesn't see: headers (282 kB, 6.2 s), reads, User Parameters, defaults (`uses.rs:411`, `:421`, `:644`) | Lowercase once, count list items, stop at each row's length |

**Uses of variables that are lost or wrong**

| # | What | Fix |
|---|---|---|
| 9 | Everything after the first `}` in a function's code is ignored, without a gap (`names.rs:54`). JMeter runs it. | Only `${` opens and its `}` closes, `\` escapes, and the call ends at its own `)` |
| 10 | No gap for `ctx?.variables`, `getContext().variables`, `ctx.with { variables... }`, an alias of `ctx`, or `binding['vars']`. JMeter sets the variable each time. Python's `//` is read as a comment (not run in JMeter). (`code.rs:60`) | Any word `variables` and any text that is exactly `vars` is a gap. In a language we don't read, any `vars` is one. |
| 11 | `query` and `script` are skipped on every element, so a JDBC Request's SQL and a WebDriver script are never read (`uses.rs:501`) | Skip them only on script elements, and read an unknown `script` as code |
| 12 | An extractor whose name can't be worked out disappears silently (`uses.rs:628`) | Report it |
| 13 | A name removed as a credential is kept as a variable called `«removed»` (`code.rs:116`) | A gap. In `ingest`, look past a line break. |
| 14 | `ok && vars.put(...)` counts as always running (`code.rs:57`) | Treat `&&` and `\|\|` like `if` |
| 15 | Timers are ordered with pre-processors. In JMeter they run after them. (`uses.rs:480`) | An order of their own |
| 16 | An empty match number counts as "all". JMeter takes one. (`uses.rs:625`) | Treat it as 0 |
| 17 | An AJP request gets no headers, cookies or defaults (`uses.rs:363`). JMeter's side is from memory. | Check in JMeter, then add it |

**Tests and limits**

| # | What | Fix |
|---|---|---|
| 18 | `no_twist_changes_nothing` compares the new code with itself. The planted secrets test has no function, no `${...}` in a text and no default value. | Compare with a fixed hash, and plant 1 to 4 |
| 19 | Suspected: above 1,000,000 uses the whole script is refused, with a message about modules. No realistic script reaches it. | Decide with the limit on dependencies in step 8 |

**Found sound:** no panic in 66,055 random scripts, stack use, errors without content, the existing scenarios byte for byte the same as before, no expected result weakened, and no personal data in the samples.
