---
name: write-report
description: Write the report of a Redthread campaign from its board, or improve the wording of one. Load the skill redthread before it.
---

# Write a report

Redthread writes the facts itself, from what is confirmed on the board. You make it read well. You can't add a finding by writing about it.

## Before

1. `get_report_context` gives the limits that nothing explains. Paragraphs and results are only there once the report was written.
2. **A cause that isn't confirmed isn't in the report.** When an important one still waits, tell the person which card to confirm in the app, and that the report can be brought up to date then. Don't write around it.
3. **Limits without a cause** go to the person, not into the report. The report gives the number and the limit, and no reason.

## Write

1. `save_report` without `wording` writes the report, or brings it up to date. Send `timezone` the first time, such as Europe/Zurich: the report keeps it for good. Ask when you don't know it.
2. `get_report_context` then gives each paragraph with its ID and the cards it rests on.
3. `save_report` with `wording` changes the words of those that read badly.

One paragraph may be empty: what was tested on. Fill it from what the files or the person say, or leave it.

For the wording:

- **Keep every number, name, run and time** as the paragraph has it. Change only the words around them.
- **Say nothing that its cards don't say.** No guesses, no open ideas, no "probably". A finding starts with the text of its card, so take out what that text only guesses.
- The first sentence says what matters to someone who reads only that one.
- Short sentences, and the words of the reader: "the login", not "POST /api/session", unless they need the request.
- Say plainly what is bad. "Checkout took 4.2 s, and 2 s is the limit", not "there is room for improvement".
- No filler, no praise, and no advice that isn't a recommendation on the board.

A paragraph that a person edited belongs to them. `save_report` refuses to change it. Leave it, or say in the chat what you would change.

## The client's version

You only write the words of the version for the team. The client's version holds public items only, and `download_report` gives it as it is. When something is missing there, ask with `request_publish`: what, why, what it means for us, and what the report gets wrong without it.

## After

`download_report` gives the file, PowerPoint or Markdown, for the team or for the client. Save it as `redthread` says, beside the files of the test. Then tell the person where it is, which limits have no cause yet, and which findings wait for a yes.
