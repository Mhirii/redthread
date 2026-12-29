# Script model

How the JMX is understood, how cascades are found, and when to ask the user.

The JMX says how the test was meant to work. The JTL says what happened. Redthread combines them, and everything else depends on it, so it is built first.

## Structure

- The JTL alone can't show what is nested in what: a transaction controller is just another row. The JMX has the tree.
- Map JTL labels to JMX elements to get thread groups, user actions (transaction controllers) and their requests.
- Labels can contain variables. `Get product ${id}` in the JMX is fifty different labels in the JTL, so turn such names into patterns from day one, and group the matching rows under one element.
- Handle transaction controllers both with and without "Generate parent sample", because that changes what lands in the JTL.
- Ambiguous matches (the same name twice, a name that is only a variable, or an exact name that another one's variables can give too) get a best guess, marked as a guess. A name that is only a variable fits every label, so it counts only when nothing else fits.
- The guess comes from the rows around it in the same thread: first the transactions it ran in, then the order of the script. At most 256 rows of a thread wait for their transaction to end. A row without a thread name gets the first element that fits.
- Unmatched labels are listed in the parse results with their row count and the reason, never dropped silently. The list stops at 1,000 different labels, followed by how many rows the rest cover. On a script made to be slow, matching gives up, and the rows left are unmatched for that reason.
- **A person can say which element a label belongs to,** when it fits none or several. That counts as a match. A certain match stays, so a wrong choice can't break one. So does a guess in another thread group than the chosen element's. The choice belongs to the run and to this version of the script: it stays when results or included files are added, and a changed script asks again.
- Requests under a parent sample that the results leave out are marked hidden, not missing.
- Skip disabled elements. Follow Module Controllers, Include Controllers and test fragments, as JMeter does: a module runs its target even when that is switched off, and an include runs the first test fragment of its file.
- An included file that wasn't given, or a module that points to nothing, is reported by element. So is a module in an included file, which JMeter doesn't follow. A script that ends up running itself is refused.

## Dependencies

For each request, work out:

- which variables it sets, through Regex, JSON, Boundary and XPath extractors (CSS and JMESPath too), and through scripts
- which variables it reads, by finding every `${name}` in its URL, headers and body, and `vars.get("name")` in its scripts
- therefore which requests and user actions depend on it, and which ones will fail if it fails

Extractors apply by JMeter scope: one placed at controller level runs for every sampler under it. Variables from a CSV Data Set or User Defined Variables have no producing request, so they create no dependency.

For each variable a request reads, walk back through its thread group:

- **The nearest request that always runs and always replaces the value is the source.** One that may not run (in an If, Once Only or similar), or that can leave the old value, counts too but doesn't hide the ones before it.
- **A failed extractor can leave the old value.** Regex, Boundary and CSS do when they have no default value. The others empty the variable.
- **Later in the script** counts only when a loop inside the thread group holds both.
- **Scripts and ForEach Controllers pass a value on.** When a script makes `authHeader` from the login's `token`, whoever reads `authHeader` needs the login.
- **Threads never share variables**, so nothing crosses thread groups.
- **A variable that nothing sets before it is read** is listed with its reader. So is one from a CSV file whose names aren't in the script.
- **Managers combine as in JMeter.** The closest header with a name wins, the closest default fills what is empty, and of Cookie and Authorization Managers only the outermost counts.
- **At most 100,000 dependencies.** Reads after that are counted, not followed.

The thread group's "action after a sampler error" matters too. If it starts the next loop, dependent requests don't fail, they never run. Count those as skipped, not as healthy.

## Cascade failures

Login fails, the token is empty, and the next thirty requests return 401. The board shows one symptom, "Login failed", with the other thirty stacked under it as "Failed after another failure".

- Attribute a failure to an earlier one only within the same thread and iteration, and only along a dependency. One exception: a request that doesn't run every time, such as a login in a Once Only Controller, counts with its last run in the thread.
- The JTL doesn't record the iteration, so infer it from sample order within a thread. A row that comes at or before the previous one in the script starts a new iteration, except when a loop repeats it, or a controller mixes the order and it hasn't run yet. A loop repeats up to its count. One that the command line can change, as in `${__P(loops,1)}`, counts as unknown. After an error that starts the next loop, so does the next row.
- Two iterations look like one when nothing in the rows shows where the first ends, as in a script that is only a loop of unknown length, or only an Interleave or Random Controller.
- **A dependency counts** when the [self-check](#self-check) finds it consistent. With too few cases to tell it counts as a guess. It doesn't when it is contradicted, or when the request fails anyway.
- A failure goes back to the first one of its chain. If several count, the earliest does.
- A failed user action goes under the first failed request inside it, and whatever that one goes back to.
- Don't attribute when unrelated requests fail at the same time. That is a **general outage**: 30 s in which at least 3 requests fail at 20% or more, and at least half of all that have 3 or more samples. Samples that needed a failed one count neither as failed nor as run. The 30 s can begin in any 10 s, and the 10 s at both ends in which all is well are cut off. The outage goes on while more than half of the requests that still have 3 samples fail, and while nothing starts because everyone waits for an answer. What fails later for a value lost in an outage goes under it.
- SLA error rates still use every failed request. Show the rate without consequences next to it, never instead of it.

## Self-check

If the model says B depends on A, the JTL should show B failing right after A fails in the same thread. Compare B's failure rate after A fails with its rate after A succeeds.

| Runs of B | Result |
|---|---|
| Fewer than 5 after A failed, or none after it succeeded | Not tested |
| B fails in less than half of those after A failed | Contradicted, and shown: the model is wrong somewhere, or B doesn't really need the value |
| In at least half, and at least twice as often as after A succeeded | Consistent |
| In at least half, but nearly as often after A succeeded | Not tested, because B fails anyway |

- The counts are kept with the result, for each run. Several JTLs of a run are checked one by one and added up.
- A run of B is left out when something else set the variable since A ran (B itself too, as when each page gives the address of the next), or when A failed and left the old value.
- Without the thread column nothing can be checked, and the rows without one are counted.

## AI step

Code runs first and does everything it can. What is left goes to the AI, mostly JSR223 scripts:

- Simple `vars.put("name", ...)` and `vars.get("name")` calls are caught by pattern matching and marked as guessed.
- Any other use of variables becomes a gap, next to what was recognised: a name put together at run time, `vars` handed to something else, a language we don't read, or a script in a file of its own. A script that never touches variables is not a gap. The AI sees only that script and its neighbours, not the whole JMX.
- **A person can say whether a dependency is real,** when it is a guess or the results speak against it. The answer is kept with the result, next to what the results say. A dependency that someone called wrong stays listed, and whoever uses it later leaves it out.
- AI answers are guesses with their own line style until the JTL check or a human confirms them.
- An answer says which variables the script reads and sets. It is kept for the project by the hash of the script, so it holds for every run with the same script, and those that have the gap are matched again. A new answer for the same script replaces it.
- Without a built-in AI, an agent such as Claude Code finds the gaps with `list_script_gaps` and answers them with `resolve_script_gap`. A gap reaches the user only if it passes the rule in [Asking the user](#asking-the-user).

## Asking the user

People hate being interrogated, so asking is the last resort.

SLAs are the one thing always required, once per campaign ([pipeline.md](pipeline.md)). For everything else:

1. Guess, mark the guess, and make it easy to correct.
2. Ask only if the answer changes the result. If a script is unclear but nothing around it failed in this run, nobody gets asked.
3. Try the AI before the user, when one is available.
4. Questions never pop up. They wait on the board as dashed cards, counted and filtered by "For you", with those that would change the report most first.
5. Unanswered questions never block the board or the report. The editor sees the assumption next to the report. The report itself doesn't mention it.

This also covers imports: a missing CSV timezone gets a best guess, for example by lining the metric up with the load curve, and a visible "guessed" tag.
