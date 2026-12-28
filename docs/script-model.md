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
- Requests under a parent sample that the results leave out are marked hidden, not missing.
- Skip disabled elements. Follow Module Controllers, Include Controllers and test fragments, as JMeter does: a module runs its target even when that is switched off, and an include runs the first test fragment of its file.
- An included file that wasn't given, or a module that points to nothing, is reported by element. So is a module in an included file, which JMeter doesn't follow. A script that ends up running itself is refused.

## Dependencies

For each request, work out:

- which variables it sets, through Regex, JSON, Boundary and XPath extractors (CSS and JMESPath too)
- which variables it reads, by finding every `${name}` in its URL, headers and body
- therefore which requests and user actions depend on it, and which ones will fail if it fails

Extractors apply by JMeter scope: one placed at controller level runs for every sampler under it. Variables from a CSV Data Set or User Defined Variables have no producing request, so they create no dependency.

The thread group's "action after a sampler error" matters too. If it starts the next loop, dependent requests don't fail, they never run. Count those as skipped, not as healthy.

## Cascade failures

Login fails, the token is empty, and the next thirty requests return 401. The board shows one symptom, "Login failed", with the other thirty stacked under it as consequences.

- Attribute a failure to an earlier one only within the same thread and iteration, and only along a dependency.
- The JTL doesn't record the iteration, so infer it from sample order within a thread.
- Don't attribute when unrelated requests fail at the same time. That looks like a general outage, not a cascade.
- SLA error rates still use every failed request. Show the rate without consequences next to it, never instead of it.

## Self-check

If the model says B depends on A, the JTL should show B failing right after A fails in the same thread. Compare B's failure rate after A fails with its rate after A succeeds.

- It matches: the dependency is marked consistent.
- It doesn't: it is marked contradicted and shown, because the model is wrong somewhere.
- A never failed: it stays not tested.

## AI step

Code runs first and does everything it can. What is left goes to the AI, mostly JSR223 scripts:

- Simple `vars.put("name", ...)` calls are caught by pattern matching and marked as guessed.
- Anything else becomes a gap. The AI sees only that script and its neighbours, not the whole JMX.
- AI answers are guesses with their own line style until the JTL check or a human confirms them.
- Cache answers by a hash of the script content, so the same script isn't analysed again for every run in a campaign.
- Without a built-in AI, gaps wait in the MCP queue for an agent such as Claude Code. A gap reaches the user only if it passes the rule in [Asking the user](#asking-the-user).

## Asking the user

People hate being interrogated, so asking is the last resort.

SLAs are the one thing always required, once per campaign ([pipeline.md](pipeline.md)). For everything else:

1. Guess, mark the guess, and make it easy to correct.
2. Ask only if the answer changes the result. If a script is unclear but nothing around it failed in this run, nobody gets asked.
3. Try the AI before the user, when one is available.
4. Questions never pop up. They wait on the board as dashed cards, counted and filtered by "For you", with those that would change the report most first.
5. Unanswered questions never block the board or the report. The editor sees the assumption next to the report. The report itself doesn't mention it.

This also covers imports: a missing CSV timezone gets a best guess, for example by lining the metric up with the load curve, and a visible "guessed" tag.
