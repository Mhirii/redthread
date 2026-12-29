---
name: compare-campaign
description: Compare the runs of a Redthread campaign, with the baseline or before and after a fix, and say what got better, worse or came back. Load the skill redthread before it.
---

# Compare the runs of a campaign

## 1. Bring everything to the board

Call `reconcile` when a run was added or analyzed again. It adds new incidents and new numbers itself, and answers with facts:

| Fact | Means |
|---|---|
| `run` | This run has a new result |
| `gone` | What the card is about is inside its limit in this newer run |
| `again` | The same problem as in an earlier run. The link is suggested already |
| `new` | No earlier run had this problem |

It also leaves a request. Take it with `claim_request`, and send `claim` with every later call that takes it. After 10 minutes without such a call, another agent can take the request. When files are still being read, it says so: wait, then call it again.

## 2. Is the comparison fair?

`compare_runs` holds a run against the baseline. Without a run of that kind there is nothing to compare: ask which one is normal, and set it with `update_run`. When that run has another type already, the person changes it in the app. Look at `same_load` and `same_scripts` **first**. When one of them is false, a difference can come from the test itself. Say that before any number.

Then `get_metrics` of both runs: the curve that differs, while all others are the same, is where to look.

Fewer users with better times proves nothing. More users with the same times is good news.

## 3. What does it mean?

- **Inside its limit now, with the same load:** the change between the two runs probably worked. Suggest it: the recommendation gets the status `worked`, with the values before and after.
- **Inside its limit now, with less load:** not proven. Say which run would prove it.
- **Better, but still over the limit:** say both numbers and the limit.
- **It came back:** what was done didn't fix the cause, or it was another cause. Suggest to open the hypothesis again, with the new run as proof.
- **New since a change:** suggest a link `affects` from the change to the symptom, when the times fit.

What was different between the runs is a card of kind `change`. If nobody wrote it down, ask. Never guess what someone deployed.

## 4. Answer

Say it in this order: is the comparison fair, what is fixed, what is still broken, what is new, and what to do next. Give both values and both runs for each point, such as "Login: 45.2% failed in Run 1, 0% in Run 2, and the limit is 1%".

Finish the request with `complete_request`, and say what waits for the person's yes in the app.
