---
name: investigate-run
description: Find out why a performance test run in Redthread was slow or failed. Says what to check first, what counts as proof, and when to stop. Load the skill redthread before it.
---

# Investigate a run

The goal is one chain from what people saw to where it started, each step with proof. Not a list of everything that looks odd.

## 1. Can the run be trusted?

Look at this before any cause, with `describe_run` and `get_job_status`:

- **Was everything read?** Files left out, a script that wasn't matched, or broken lines limit what you can say. Tell the person.
- **Did the load happen?** Compare the users and the throughput with what the script asks for.
- **Did the load generator hold?** Failures with `BindException` or `OutOfMemoryError` were made by the test itself, and never reached the server. Say so before anything else.

## 2. What went wrong first?

1. `list_incidents` gives them by importance, with what each led to.
2. Take the **earliest** incident that isn't a consequence of another one. What is in `consequences` failed because of it, and needs no cause of its own.
3. Read the codes. A 500 or 503 is the server, a 401 or 403 after a failed login is a consequence, and the same time for each failure (such as 30 s) is a timeout that cut the request off.
4. No limits set? Then nothing is broken, only slow. Ask for the limits.

## 3. When, and with how much load?

`query_run` on `counts` shows how times and failures went over the whole run. It has no users: those are in the phases of `describe_run`, and in `all_threads` of `rows`. Hold them side by side:

- **It grows with the users** and comes back when they leave: something is full, such as a pool, the CPU or a lock.
- **It starts at one moment** with the same load: something happened, such as a restart, a job, or a failover.
- **It gets worse for hours** with the same load: something isn't given back, such as memory or connections.
- **Only one request is slow**: look at what only that one uses, such as a query or another service.
- **All of them are slow together**: look at what they share.

**Then the servers.** `get_metrics` gives each curve with its lowest, average and highest value during the run. Hold them against the baseline: a curve that is the same in both runs explains nothing. For one that isn't, get its values from 2 minutes before the trouble began. A curve that reached a flat top **before** it is the best lead there is. No metrics? `what_to_fetch` says which to ask for.

Then look at `rows` in a window of a few minutes around the start: which request, which code, how many users. `latency` near `elapsed` means the server took long to begin. A long `connect` means that connections were hard to get.

## 4. What counts as proof

| Claim | Needs |
|---|---|
| "A fails because of B" | B fails first, for the same users, and A is fine where B is |
| "It is the load" | The time follows the users up **and** down |
| "The pool is too small" | A curve of the pool at its limit, before it got slow, and requests that don't use it stay fast. Slow **before** it was full: then the slow requests filled it, and the pool is only an effect |
| "The fix worked" | A second run with the same load. See `compare-campaign` |

Look for what speaks **against** your idea too, and link it with `contradicts`. An idea that nothing could prove wrong isn't worth a card.

## 5. Put it on the board

- First give each cause to the agent `redthread:sceptic`, with its evidence and the IDs. Only what holds gets `how_sure` high.
- No symptom yet? Call `reconcile`: Redthread makes the cards for its incidents itself. Never write a symptom that it already found. It also leaves a request to look at the board. That is this work, so claim it, and complete it at the end.
- Suggest the cause with its evidence, recommendation, questions and links in **one** `propose_ops`. Unrelated ideas go into calls of their own.
- A picture of a file, such as a dashboard, is evidence too: `{type: file, file}`, with its time and what to see on it.
- `root_cause` for the first link of the chain that the files prove, such as the full pool. What made that happen, when no file shows it, is an `open_question` linked to it, and no reason to doubt what is proven. Nothing proven? Then a `hypothesis`, with `would_settle`.
- At most three ideas for each problem, the likeliest first.
- A drawing says more than a sentence. Try its query with `query_run` first.

## 6. Stop when

- each important incident has a cause with proof, or one open question that says what is missing and who may know it, or
- the results can't tell more. Then say what would: a log, a metric, another run.

End with a short answer: what happened, when, how many it hit, why, how sure you are, and what waits for the person's yes in the app.
