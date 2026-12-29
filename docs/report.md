# Report

Formats, client and internal versions, structure.

Markdown is the single source.

- **v0:** one Markdown file, from "Download report" on the page of a campaign. It has tables and no charts, no IDs and no links into the app.
- **Zip:** main report plus the other Markdown files, CSVs and PNGs. The charts come with it.
- **PowerPoint**, in the same dialog, with a chart of each run. It has a neutral style until a team brings its template.
- **v1:** the template of the team, then PDF converted from that deck.

**Two versions**

- **Internal:** built from public and internal items.
- **Client:** built from public items only. The AI that writes it never receives the hidden ones, so it can't hint at them. This is safer than telling it to keep quiet.
- Private items never go into a report, not even into one that their owner downloads.
- **A client gets a file.** Viewers have no report in the app: an editor downloads the client version and hands it over. Before that, the app counts the confirmed causes and the broken limits that the file doesn't explain, because the client can't see the cards. The file says nothing about them.
- With an external agent, write the client version in a fresh session with a public-only token. A session that has already read internal items can let them slip.
- After writing, search the client version for the titles and distinctive values of internal items, and show any match before export.

**Leaving something out is fine; saying the opposite is not.** Before an export, a separate check compares the client version with the internal items and warns the editor privately when they contradict each other, for example "all SLAs passed" when a hidden card shows the test was invalid. It also looks for things nothing explains, such as a gap in a chart, and offers a neutral sentence. The editor decides what to change. The warning never appears in the report or to viewers.

## Structure

Written from the board, section by section:

1. **Summary**, with the verdict against the SLAs, a verdict in words for each run and how much it takes ([pipeline.md](pipeline.md)), and what changed from each run to the next
2. **How we tested:** runs, load model, environment
3. **Results**, per run and per scenario, compared with the baseline
4. **Findings**, one per confirmed cause, from symptom to root cause. When the user action that the first symptom is called after was over its limit in several scenarios, a sentence names them with their values, also when each scenario numbers it differently
5. **Recommendations**, linked to the root causes they fix

How each part looks and behaves is under "Report" in [HANDOFF.md](../design/HANDOFF.md#report).

**Only proven things**

- The report holds confirmed hypotheses and root causes, their recommendations, and measurements. Open ideas, questions and ruled out ideas never appear, in no version and no export.
- If a limit is broken and no cause is confirmed, the report gives the number and the limit, and says nothing about why. The editor sees these listed as "Limits without a cause".
- An assumption behind an unanswered question is shown to the editor next to the report, never in it.

**The verdict of a run**

- It says whether the limits were met, how many of the checked user actions went over one, and the share of failed requests. The verdict alone stands again under "Results" and below the chart on its slide.
- "Not met over the whole test" is for a run that kept its limits at its highest load, such as one with a slow ramp-up. "Met over the whole test, but not at every load" is the other way round. "As far as they could be checked" is for one with too few samples somewhere, or with steps that never ran.
- A run whose load generator had problems can't be judged. Then nothing else in the summary speaks about its limits.
- A load test handled its load only when it met all its limits at the highest load that was held, and when its failures were checked or there were none. It didn't when a load is known at which they broke. Other kinds of runs say nothing about it, but a baseline that broke its limits says that.
- It never says "ready", "passed" or "failed", because whether that is enough is for a person to say.

**Results**

- Pick a run and a scenario. The chart comes first (users, response time, hits, errors), then what stands out, then the table with broken limits in red.
- The averages in the chart and the table must match.
- The client's tables have user actions only, or requests when a run has no user actions. Ours have both.
- A sentence about a time gives the time and no phase.
- How many requests failed later is only said together with the request in which most of that began, how often it failed itself, and with which code. When no request is behind more than half of it, nothing is said.
- A sentence about an incident takes a limit only from its worst sign, or from the user action around it, and only for the same kind of trouble. What else went wrong at that time says nothing about it.
- The client's version doesn't name a request inside a user action, unless it has a limit of its own. It names the user action when that had the same trouble, and otherwise says "Submit order (one of its requests)".
- It also leaves out slow moments that ended, broke no limit and stayed at half of the lowest limit or below.
- The share of users of a scenario is what the script says. Without that, it is measured, from the most users of each at one time. Without either, the column isn't there. With several runs, all shares are those of the newest, because those of different runs don't add up.
- Failures of the load generator itself come first in the results of their run, in both versions and in the same words: how many, and that they never reached the server, or not with everything they needed.
- Time left out of the numbers is shaded, and the report says so. Only time that a confirmed card marks as invalid can be left out, never ramp-up. It is left out in whole buckets of 10 s, and cut where it reaches into the ramp-up. This is the only exception to "Nothing is excluded" in [pipeline.md](pipeline.md).

**Text**

- The page of a campaign's report has both versions, and is for people who can edit. In the client's, a dashed line names each finding and recommendation that the client doesn't see. Publishing one happens on the board, and an update then brings it in. A sentence that only a person can write, such as what was tested on, asks for it there and stays out of the file until then. The board leads there with "Write report", and with "Report" once it is written.
- The page also has up to three numbers under its title, and for each run and scenario its chart and the table of the file. They are of the runs that the report covers, and always as they are now.
- On screen the report starts with its verdict in large letters, and a strip with every run: its users and response times as a small chart, and how many are over a limit. A run without limits says "No limits", and one that can't be judged says so. The strip isn't in the file.
- A recommendation that isn't connected to a confirmed cause isn't in the report. The page of the internal version says how many there are, before writing and on a written report. The client's version and the files never do.
- What the report leaves out and whether it is up to date stands under the outline. The evidence opens beside the text, which keeps its place. In a narrow window, all of it stands below the text.
- After "Write it", the parts appear one after the other, once. Any key or click shows all of them.
- On screen, each sentence shows the cards it rests on, and pressing one opens the evidence beside the text. The client version and exports show none.
- Every paragraph can be edited in place. Once edited it belongs to the person, and an update leaves it alone.
- If a card behind a sentence changes, the sentence is marked. A new run offers an update.
- Without AI, the report is filled from fixed sentences. An agent can then improve the wording through MCP.

**Write and update**

- "Write report" and "Update" do the same, for one version at a time and from every run with current results. They store the sentences as paragraphs of the board.
- An update writes new and changed sentences, also over an agent's wording. It never touches one that a person edited, and without a difference it writes nothing.
- A paragraph belongs to its card, or to the kind of sentence with what it is about. So a new card in between moves nothing.
- A sentence that the report no longer has stays stored and shows nowhere. It is back when its cause is confirmed again.
- One undo of the person who asked takes the whole update back.
- **A sentence is marked** when it would be written differently now. A person can write their own, take the written one back, or say that it is still true. A sentence that is still true counts as theirs from then on.
- **The file** has the stored sentences, and the written one where nothing is stored, or where a card behind the stored one no longer counts, such as a cause that was reopened. A file without some of the runs has the written sentences about the measurements too, so that they count only its own runs. Tables, titles and what is proven are always as they are now.
- **The timezone** of whoever writes the report first stays that of the campaign, for both versions.

**Client version**

- No finding or recommendation shows until someone ticks it, and only checked ones can be ticked. Ticking makes it public, with the dialog and the rules in [domain.md](domain.md#visibility), so it can't be undone with Ctrl+Z.
- Hidden parts show as dashed lines, to the editor only. The summary may only use what is shown.
- Edits in one version don't carry over to the other.
- An AI that wants something shown makes the [four-part request](domain.md#visibility).

## Export

Exports always use the team's own style, whatever theme someone uses. The formats, and which version brings them, are at the top of this page.

- **Choices:** for us or for the client, and which runs. "Every run" and "Only what matters" tick them, and each can then be ticked by hand.
- **What matters** is a run that broke a limit, one that a finding is about, the baseline, and the latest run, because it says whether a fix helped. When only the latest would be left, it is every run. For a client it is the first choice.
- **Showing cards to the client:** in the client version, "Show to the client" lists the cards that only the team sees. One that nobody has checked has "I checked it" right there, as on the board. A root cause brings the way to it along, as far as each card is checked. All of them become public in one step, by the rules in [domain.md](domain.md#visibility). Undo skips it like any other, so the message has a button that makes the same cards internal again.
- **Times** in a file are in the timezone of the stored report, or else of whoever downloads it. The file names it once.
- A run without current results is left out, and the app says so before the download.
- **The name** is the one of the campaign, and our version has " (internal)" after it.
- **The slides:** title, summary, "How we tested", then for each run its chart, its sentences and the table of the whole run, one for each scenario, for each finding and for each recommendation. There is no preview. What was found comes first in the summary, after a run that can't be judged because of its load generator. The summary has up to three big numbers, but not when its stored sentences are older or a person's, because the two could disagree.
- **Nothing gets smaller or is cut off.** What doesn't fit goes to a second slide, "(2)". A table has at most 10 rows, those over a limit first, and says how many of how many rows are shown.
- **What is counted has its own name.** A table with user actions only says "Times run", one with requests says "Requests". With more than one judged test, what broke a limit did so "in at least one test".
- **The chart** is a real one that can be restyled: users on the left, average response time on the right, over the time of day. It has at most 300 points, each with the most users and the average over all its samples. Time that is left out is a gap. The response time ends before the last 10 s when the test stopped inside them, and leaves out up to 30 s at the end with less than 80% of the usual samples, the median of the ten slots before: what still runs then is mostly what is slow, or only what is quick. With fewer than 13 slots, only a last one with less than half as many samples as the one before is left out. The page draws the same. Its numbers can't be edited in PowerPoint.
- **A finding shows** the first screenshot among the evidence of its cards, or else the chart of the run of its first symptom, with the time it began. A client always gets the chart, because the board never tells them which file is behind a piece of evidence.
- The file is written by `crates/report/src/slides/`. Its colours and typeface are only in `parts/theme.xml` there.
