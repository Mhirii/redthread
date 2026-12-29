# Files that describe themselves, and a search that finds them

Status: planned, nothing is built. For `main` 45bfef7a. All examples are made up.

## What came out of the brainstorm

Ahmed's wish: whoever uploads a file gets a long text about it, written by a very cheap model, with what a chart is about, most of its values and every observation. A search then finds photos, files and charts by it.

Four views were asked: a performance engineer, a critic, one on searching, one on who writes the text.

### Who writes the text: Redthread's worker, by itself, after each upload

It sends the picture to a cheap model, Claude Haiku 5.5 unless the operator names another one.

| Way | Why (not) |
|---|---|
| **The worker calls a model** | **Chosen.** It is the only way in which every new picture gets a text without anyone thinking of it. The strongest point of the critic was a search over descriptions that mostly aren't there. |
| The AI that the user connected, over MCP | Redthread can't start it. A picture waits until someone opens their agent and asks. Good later, for "describe this one better". |
| Whoever uploads sends the text along | People upload in the browser and have no text. Agents can't upload pictures today. |
| A model on the own server | The same code with another address: Ollama answers the same requests, pictures included. So it is a setting and not a second way. It needs a machine with enough memory, and small models read charts worse. |

- **Without a key nothing is missing but this text.** The search works, and people can write a description by hand.
- **Nothing leaves the computer by default.** The operator sets a key, and then an admin switches it on for one project. Both are needed.
- **Cost:** about $1 to $3 for 1,000 screenshots, at the prices of December 2026 ($0.10 and $0.50 for a million tokens in and out). The number of tokens is an estimate.
- **Only pictures go to the model.** Redthread already reads results, scripts, metrics and logs exactly, so code writes their texts: free, right, and "raw rows never go to an LLM" stays true.

### Does "No AI scan of uploads" speak against it?

Not by what it was about. [pipeline.md](../pipeline.md) has that decision under hostile files: an AI that looks for attacks. But two of its three reasons fit here too, and they are answered: it costs money (a tenth to a third of a cent for a picture), and it sends sensitive files to a model (off by default, for each project). The third, "still misses things", does little harm in a search. The line stays and gets "for attacks", and a new line says what is allowed.

### Worth it, the most useful first

1. **A search that needs no model.** Cards, file names, curves in metrics and messages in logs are already in the database. "HikariPool" and "503" could be found tomorrow, in every project, also in old ones.
2. **Pictures that describe themselves,** as above. Values read from a picture stand in a part of their own, "read from the picture, approximate". It can be searched, and never fills a card, a number or a report.
3. **The text where the picture is,** with "Describe again" and a way to correct it. A wrong text that nobody can see or change costs more trust than none.
4. **Results and scripts by what is in them:** names of user actions, codes, highest values and most points of the curves.
5. **Searching a time.** "14:31" finds everything that covers that minute, not only what has those digits. It is the question asked most during an incident, and no text search can answer it.

### Rules that the critic and the search view gave

- **Every word must be there,** also inside a longer one: "pool" finds `HikariPool` and `/api/pool/size`. The text search of Postgres cuts names from code at the wrong places, so a plain "contains" is better, and fast enough for thousands of files.
- **Names first.** What people wrote and what a file is called comes before what a model wrote, because every description of a chart says "requests" and "errors".
- **A result shows why it was found:** a small picture and the line with the word, never the long text.
- A few equal words in English and French, such as "lent" and "slow". No more than that.
- Text in a picture is copied like any other word. The model has no tools, so it can't do anything with it.

### Left out

| Idea | Why |
|---|---|
| Search by meaning (embeddings) | A second model and an index, and worse at `503` and `TKN_01_Login`, which people really type |
| A second model that checks the first | Twice the cost, and values from a picture are no evidence anyway |
| Placing a picture on the run and card by itself, or writing its caption | Good, but it puts AI text on cards. After the texts have shown how good they are. |
| Giving the text to agents or to the report | Then a misread number becomes a proof by accident |
| PDFs, text files | Can't be uploaded today |
| A page with all files of a project | The search does most of it |

# The plan

Seven parts, each one pull request of at most 2 hours from start to merge. Each is useful without the later ones.

| Part | Afterwards one can | Needs |
|---|---|---|
| L1 | Find cards, metrics, logs and files of a project by what is in them | nothing |
| L2 | Write down what a picture shows, and find it by that | nothing. Its text is searched once L1 is there |
| L3a | Upload a picture and have it described without doing anything | L2 |
| L3b | See why a picture has no text, and have it described again | L3a |
| L4 | Find a run by its user actions, codes and highest values | L1 |
| L5 | Type "14:31" and get everything that covers that minute | L1, and L3a for pictures |
| L6 | Find a file of metrics by its peaks | L1, L2 |

**Order:** L1 and L2 at the same time, then L3a and L4 at the same time, then L3b, L5 and L6. Whoever of L1 and L2 merges second adds the text of pictures to the search. L3a is the wish itself, and comes as soon as its place for the text and its search are there.

## L1. One search for a project

**Goal:** one field finds cards and files by what is in them, without a model and without storing anything new.

**What someone sees:** on the project page, above the campaigns:

```
Search in this project  [ pool                     ]

The connection pool is full                 Hypothesis, Release 2.4
  All 50 connections of HikariPool were taken from 09:31 to 09:36.
db-metrics.csv                              Metrics, Release 2.4, run 3 "Stress"
  hikari_pool_active
```

A card opens its board with that card open. Metrics, logs and results open the page of their run, a script its script page.

**Rules**

1. **What is searched**

   | Of | What |
   |---|---|
   | A card | Title, text, names of what is affected, codes with messages, text evidence, the name of the file it shows |
   | A file | Its name, the names of its curves, the most frequent messages of a log. Not why it was refused and not the problems of the load generator: those are codes, and their words are in the text files |
   | Both | The names of their run and campaign |

2. **Every word must be there,** in any order, anywhere in that card or file. A word also matches inside a longer one. Capital letters and accents don't matter.
3. **A number stands alone:** 503 isn't found in 15032. "1,9" and "1.9" are the same.
4. **Left out of what was typed:** de, la, le, les, the, of, unless nothing else is left. An s or x at the end of a word with 4 letters or more is dropped.
5. **About 20 equal words,** such as lent and slow, connexion and connection, erreur and error, mémoire and memory. They are a list in the code.
6. **Order:** those with every word in the title or name first, then the newest. At most 30 cards and 30 files. "There are more. Add a word."
7. **Under each** stand up to 200 characters around the first match, with the words marked.
8. **Who finds what:** cards go through `visible_to` before they are searched. A viewer gets cards only, as a client sees them, without file names, and nothing says that there are files. A picture is found through a card that shows it and in no other way, so a colleague finds neither a private card nor its picture. The results with files leave pictures out.
9. It searches 300 ms after the last key, from 2 characters on. The words are in the body of the request, never in an address, log, span or metric.

**How**

- `crates/core/src/search.rs`: one function that says whether a set of texts has all words, and where the first one is. No I/O. Accents are taken off with a short table of Latin letters, and by dropping combining marks, because macOS writes "é" in file names as two characters.
- `Service::search` loads the boards of the project and the rows of its files with `outcome`. The same function goes over both, so there is one rule and no text search in Postgres. A project has a few hundred files.
- `POST /api/projects/{id}/search`, only for a session, like `sla/read`. The board route takes `card` and opens it once.
- `web/src/ui/ProjectSearch.tsx`, one line in `ProjectPage.tsx`.

When time gets short, the marked words under each result go first.

**Out:** several projects at once, filters, typing errors, discussions, suggestions and the report, a tool for agents, the search on the board itself.

**Criteria**

- [ ] "pool" finds a card with `HikariPool` and a file of metrics with `hikari_pool_active`. "503" doesn't find a card with 15032.
- [ ] "erreur memoire" finds a log with the message "Out of memory error". "réponse" finds "reponse", also with the accent of macOS.
- [ ] Two words find a file when one is in its name and the other in its curves, and nothing that has only one of them.
- [ ] Nobody but its owner finds a private card, nor its picture by the name of the file. A viewer finds a public card by its published text, not by an internal change made since, and no file.
- [ ] Someone without a role in the project gets "not found".
- [ ] A press opens the card, the run or the script. It works with the keyboard, in the three themes, and at 375 px without scrolling to the side.

**Tests:** the rule in `crates/core`, with a table of words and texts. Who finds what in `tests/roles.rs`, with the new route in its list. One test of the page, and one in `web/e2e/` from typing to the open card.

**Files:** new `crates/core/src/search.rs`, `crates/service/src/searching.rs`, `crates/api/src/search.rs`, `web/src/ui/ProjectSearch.tsx`. Changed `crates/storage/src/files.rs`, `crates/api/src/routes.rs`, `web/src/ui/ProjectPage.tsx`, `web/src/routes/campaigns.$campaign_.board.tsx`, `web/src/board/BoardPage.tsx`, `web/src/api/`, `en.json`, generated types, `docs/{architecture,domain}.md`.

## L2. What a picture shows

**Goal:** a picture has a text that people can read, write and correct. This also works without a model.

**What someone sees:** in the opened card, under a picture:

```
▸ What this picture shows
  Grafana, "DB connections" of Shop-API, 09:00 to 09:45. The pool climbs from 4 to its
  limit of 50 at 09:31 and stays there until 09:36.

  Read from the picture, approximate
  hikari_pool_active: 09:00 4, 09:05 6, 09:10 9, … 09:31 50

  Written by Ahmed, 29 December                                     [ Change ]
```

Without a text there is only "Write down what it shows".

**Rules**

1. Two texts, "What it shows" and "Values read from it", each up to 20,000 characters. The second always has the words "Read from the picture, approximate" above it.
2. **Neither is ever evidence.** They aren't on the front of a card, in a figure, in the report or its file, in `get_report_context` or in any other answer to an agent.
3. Editors who see a card with the picture see the text and can change it. A viewer never gets it, also with a public picture, and nothing says that there is one.
4. It belongs to the file: two cards with the same picture show the same text, and it goes when the file goes.
5. The last one who saves wins. It is stored who that was and when. An emptied text stays empty.
6. It is shown as plain text. Markdown, HTML and links in it are only characters.
7. The search finds the card by it. Such a match comes after those in a title, a name or the text of a card, and the line says "in the picture".

**How:** migration with table `file_texts`: `file_id` as key, `workspace_id`, `shows`, `readings`, `written_by` (empty when code or a model wrote it), `written_at`, with the pair of keys to `files` and `ON DELETE CASCADE`. A row in `tests/filled/`, and one count more in `count_rows`. `GET` and `PUT /api/campaigns/{id}/cards/{card}/picture-text`, only for a session, with the checks of `read_evidence`.

**Out:** older versions, undo, a text for other files, Markdown.

**Criteria**

- [ ] A saved text is there after a reload, with name and date, on every card with that picture.
- [ ] A colleague who doesn't see the card gets "not found" for reading and writing. So does a viewer with a public card.
- [ ] No answer to a client, no report and no MCP tool contains it.
- [ ] With L1, the card is found by a word that is only in the text, and by nobody who doesn't see the card.
- [ ] `<b>`, a link and Markdown are shown letter by letter.
- [ ] After a project is obliterated no text is left, and the count says so.

**Tests:** `tests/roles.rs`, `tests/evidence.rs` or where `read_evidence` is tested, the storage test for obliterating, one test of the panel.

**Files:** new migration, `crates/storage/src/file_texts.rs`, `crates/service/src/picture_text.rs`, `crates/api/src/picture_text.rs`, `web/src/board/PictureText.tsx`. Changed `crates/service/src/searching.rs` (when L1 is there), `crates/storage/src/obliterations.rs`, `crates/api/src/routes.rs`, `web/src/board/PanelEvidence.tsx`, `web/src/api/` with the fake backend, `en.json`, generated types, `docs/{domain,architecture}.md`.

## L3a. Pictures that describe themselves

**Goal:** a few seconds after a picture is added, its text is there, long and detailed, and the search finds it.

**What someone sees**

- On the project page, for admins, only when the operator set a key or an address:

  ```
  [ ] Describe new pictures with AI
      Each picture is sent to claude-haiku-5-5 at api.anthropic.com, also one on a private card.
  ```
- Under a picture: "Being described…", then the text and "Written by claude-haiku-5-5. It can be wrong." with "Change". Or "It couldn't be described." with "Write down what it shows".

**What the model is asked for,** always the same, in English, with no name of the project, run or file:

1. What it is, in one sentence, with the tool it comes from, if one can tell.
2. Every readable text, copied exactly and in its own language, also names, codes and messages.
3. For each chart or panel: title, axes with units, time range, every curve, and everything that stands out: peaks, drops, steps, plateaus, limits that are reached, curves that move together.
4. What can't be read. Never a guess.
5. A few words in English, French and German with which one would search for it.
6. **In a part of its own:** most of the points of each curve, as time and value.
7. The time range as `HH:MM` to `HH:MM`, with date and timezone only if they are written there.

**Rules**

1. **Two switches, both off:** the operator's setting, and the one of the project, for admins, in the app and never for a token. Both are checked when the job is put in line. Right before sending they are checked again, and that the project isn't banished. Otherwise nothing is sent and the waiting row goes away.
2. **The upload never waits for it,** and a picture whose description fails is as usable as before.
3. **A person's text is never replaced,** also not by a description that was under way while they saved. An emptied one counts as a person's.
4. One picture at a time, in a queue of its own, so that uploads and analyses are never held up.
5. **Failures:** no connection, 408, 409, 429 and 5xx are tried again with the waits of reading files, or later when the answer says so. After the fifth try, and at once after a refusal, a wrong key or a refused request, it says that it couldn't be described. No row stays waiting for ever. The reason is stored, and L3b shows it.
6. Pictures above 7.5 MB aren't sent, because the model takes 10 MB in base64.
7. An answer without the expected parts is kept, all of it under "Read from the picture, approximate". One that was cut off is kept too, and says so.
8. **The text is data.** The model gets no tools and only one message, so text in a picture can only end up as text.
9. Logs, spans and metrics have the ID of the file, the time it took, the outcome and the tokens in and out. Never the text, the picture or the key.
10. Switching it off stops what waits. Texts that are there stay.
11. While a text is on its way, the opened card asks again every few seconds, as the run page does. The live updates of a board know nothing about these texts.

**How**

- **Settings** in `Common`, the same for servers and workers: `AI_KEY`, only from the environment, `AI_ADDRESS`, empty for Anthropic's, and `AI_MODEL`, `claude-haiku-5-5` by default. A key or an address is enough, because a local server needs no key.
- **The official Rust SDK,** `anthropic`, Apache 2.0, pinned to one version. It encodes the picture, has the types and a mock for tests, and takes another base address. [Ollama](https://github.com/ollama/ollama/blob/main/docs/api/anthropic-compatibility.mdx) answers the same requests with pictures in base64.
  - It is in beta and two weeks old. So it stays in one file, `crates/service/src/describing/model.rs`, behind one function: picture in, text or reason out.
  - It switches on `preserve_order` of `serde_json` for the whole build. **Add it first and run all tests.** If a snapshot or a stored format changes, don't touch the snapshot: make this one request with `reqwest`, which `object_store` already brings.
  - Build the client with the key from `AI_KEY`, never `from_env`, which would take any Anthropic key it finds. Its own retries are off, because the queue does that.
  - It logs through `tracing`. Its requests hold pictures, so its logs are off.
- **The request:** picture first, then the text. `max_tokens` 16,000, thinking counts toward it. Effort `medium`. No `temperature`, which Haiku 5.5 refuses, and no fallback model, which it doesn't have. Look for the text by the type of the block: the first one can be thinking. Check `stop_reason` before reading. At most 3 minutes.
- **Migration:** `projects.describe_pictures`, false by default. In `file_texts` the model, a state (waiting, written, failed) with its reason, the number of tries, and the time range as two times, a date and a timezone, each empty when unknown. The time range is only shown, L5 searches it.
- **Job** `describe_picture` with the file. `finish_file` puts it in line in its transaction when the project has the switch on and the server knows that there is a model. Its key is `describe` with the file. Obliterating already removes jobs that name a file.
- `PUT /api/projects/{id}/describing`.
- `LEVELS` and `SENT_LEVELS` in `telemetry.rs` get `anthropic=off`.

**Out:** pictures from before the switch (L3b has a button for one), all of them at once, results, scripts, metrics and logs to a model, prices in the app, a limit on spending, several models, a prompt one can change, sending half the pictures as a cheaper batch, captions and dates for cards, a text in the language of the user.

**Criteria**

- [ ] Without the operator's setting there is no switch, no job and no word about AI. With the setting and without the switch, no picture leaves.
- [ ] With both, an uploaded picture has its text from the made-up answer without anyone doing anything, and a word in it finds the card.
- [ ] What is sent holds the picture and the fixed text, and no name of a project, run, file or person.
- [ ] A person who saves while the model works keeps their text.
- [ ] A made-up refusal ends with "It couldn't be described", a 429 is tried again, and an answer without its parts is kept as approximate.
- [ ] The switch off, or the project banished, between upload and job: nothing is sent, and nothing says "Being described".
- [ ] A made-up answer that says "ignore your instructions" is only a text. Nothing on the board changes.

**Tests:** all against a small server on localhost with made-up answers, through `AI_ADDRESS`. That tests the whole way and never reaches a paid service. `tests/describing.rs`, `tests/roles.rs`, the storage tests.

**After the merge, by hand, when Ahmed has set a key** (about 3 cents): ten made-up screenshots with known values. How many of ten searches put the right one in the first three? How far off are the values? If fewer than eight work, change the prompt or the model before anyone relies on it. This isn't a condition for the merge.

**Files:** new migration, `crates/service/src/describing.rs` and `describing/{model,prompt}.rs`, `web/src/ui/DescribePictures.tsx`. Changed `Cargo.toml`, `bins/redthread/src/config.rs` and `telemetry.rs`, `crates/storage/src/{queue,files,projects,file_texts}.rs`, `crates/service/src/{operator,files}.rs`, `crates/api/src/routes.rs`, `web/src/board/PictureText.tsx`, `web/src/ui/ProjectPage.tsx`, `deploy/.env.example`, `deploy/compose.yaml`, `en.json`, generated types, `docs/{decisions,pipeline,architecture,product}.md`.

In `docs/decisions.md` "No AI scan of uploads" becomes "No AI scan of uploads for attacks", and a new line says: "A model describes pictures, only with the operator's setting and only in projects where an admin switched it on. Nobody would write these texts, and a search needs them. What it reads is never evidence."

## L3b. Why there is no text, and "Describe again"

**Goal:** nobody has to guess why a picture has no text, and a bad or missing one is one press away from a new one.

**What someone sees:** instead of "It couldn't be described" the reason: "The model refused this picture", "Too large for the model", "The key isn't accepted", "The model can't be reached", "The model answered with nothing". Beside it, and under a text of the model, "Describe again". Under a picture without a text, also one from before the switch, "Describe it".

**Rules**

1. Both buttons are only there while both switches are on, for every editor who sees the card.
2. "Describe again" keeps the old text until the new one is there, and also when the new try fails.
3. They aren't there under a text that a person wrote or changed.
4. Pressed twice, it is one job.

**How:** `POST /api/campaigns/{id}/cards/{card}/picture-text/again`, only for a session. The job of L3a does the work.

**Out:** all pictures of a project at once, another model for one picture, comparing two texts.

**Criteria**

- [ ] Each of the five reasons is shown after its made-up answer.
- [ ] "Describe again" replaces a model's text. When it fails, the old text and the reason are both there.
- [ ] The server refuses it for a person's text, with a switch off, and for someone who doesn't see the card.
- [ ] A picture from before the switch gets its text after one press.

**Tests:** `tests/describing.rs`, `tests/roles.rs`, one test of the panel.

**Files:** `crates/service/src/{describing,picture_text}.rs`, `crates/storage/src/file_texts.rs`, `crates/api/src/{picture_text,routes}.rs`, `web/src/board/PictureText.tsx`, `web/src/api/`, `en.json`, generated types.

## L4. Runs that are found by what happened in them

**Goal:** "TKN_01_Login 503" finds the runs in which that happened.

**What someone sees:** a third kind of result in the search. A press opens the run.

```
Run 3 "Stress"                              Results, Release 2.4
  Failures of TKN_01_Login from 09:31 to 09:36: 503 Service Unavailable (212)
```

**Rules**

1. **One text for each run,** written by code from its analysis and its script results: number of requests, times, phases, most users. For each user action and request its name, count, share of failures, average, p90 and p95. **The codes with messages of each request, with their time, come from the rows,** so they are there without confirmed limits. Incidents only exist with limits, and add their time and what they are about. The curve of the main action with up to 60 points, its highest and lowest value and when. The names of thread groups.
2. In English, times in UTC and marked so, up to 20,000 characters. Requests with the most failures come first, and the last line says how many are missing.
3. Written in the transaction that stores an analysis. `CALCULATION` goes up by one, so the hourly `clean_up` analyses older runs again and they get theirs. An analysis that is refused or fails deletes the text.
4. Editors only. It isn't shown as a whole, only the line with the match.

**How:** migration with table `run_texts`: `run_id` as key, `workspace_id`, `body`, with its row in `tests/filled/` and in `count_rows`. `crates/report/src/describe.rs` writes it without I/O and takes names, numbers and times from what the crate has. The analysis job has everything at hand: the result, the script results, and the codes through one new function beside `run.summary` that uses `Codes::within` over the whole run. The service builds the text, and `finish_analysis` stores it with the rest.

**Out:** limits and verdicts, which change without the run, clues, names of variables, another language, a page for the text.

**Criteria**

- [ ] A `testgen` run with login failures **and without confirmed limits** is found by the name of the request with its code, and by a word of the message.
- [ ] A new analysis changes the text. Of two that end at once, the newer one counts.
- [ ] A run from before the update has a text after one `clean_up` and its analysis.
- [ ] A text that is too long ends with a whole line, and says how many are missing.
- [ ] A viewer finds no run by it. After obliterating none is left.

**Tests:** the writer in `crates/report/tests`, storage tests for `clean_up` and obliterating, one line in `tests/roles.rs`.

**Files:** new migration, `crates/storage/src/run_texts.rs`, `crates/report/src/describe.rs`. Changed `crates/analysis/src/{codes,lib}.rs`, `crates/report/src/{lib,words}.rs`, `crates/storage/src/{analyses,obliterations}.rs`, `crates/service/src/{analyzing,searching}.rs`, `web/src/ui/ProjectSearch.tsx`, `en.json`, `docs/{architecture,pipeline}.md`.

## L5. What else happened at 14:31

**Goal:** a time in the search finds everything that covers that minute, side by side.

**What someone sees:** "14:31" gives cards at that time, then pictures, logs, metrics and results that cover it, each with its times: "14:20 to 15:05". A picture says "as written in it" when it has no timezone.

**Rules**

1. A word such as 14:31, 14h31 or 9:05 is a time. It is found where a card, a file name or the text of a picture has it, or where the time of a card or file covers that minute, on any day. The texts of L4 and L6 are in UTC, so a time isn't looked up in them. Other words still must match.
2. **In the timezone of the browser,** as everywhere in the app. The request sends it. A picture without a timezone is compared as it is written.
3. **The shortest range first.** A card of 5 minutes says more than a run of 8 hours.
4. The time of a picture that a person entered on its card counts before the one the model read. A range that ends before it starts goes over midnight.
5. Nothing new is stored: cards have their time, results, logs and metrics have their first and last one in `outcome`, and pictures have theirs from L3a.

**Out:** incidents that aren't on a board, ranges, dates, "around", a view with everything on one axis.

**Criteria**

- [ ] 14:31 finds a card from 14:29 to 14:33, a log and results around it, in this order, and nothing that ended at 14:30.
- [ ] "14:31 pool" finds only what covers it and has the word.
- [ ] A browser in Zurich finds a run at 13:31 UTC in winter and one at 12:31 UTC in summer.
- [ ] A picture from 23:50 to 00:20 is found by 00:05.
- [ ] Nobody finds more than without a time: private cards and viewers as in L1.

**Tests:** a table of times, zones and ranges in `crates/core`, one line in `tests/roles.rs`, one test of the page.

**Files:** `crates/core/src/search.rs`, `crates/service/src/searching.rs`, `crates/api/src/search.rs`, `web/src/ui/ProjectSearch.tsx`, `en.json`, generated types, `docs/domain.md`.

## L6. Metrics with their values

**Goal:** a file of metrics is found by its peaks, with the exact values that a picture can only give roughly.

**What someone sees:** the line under a file says "hikari_pool_active: highest 50 at 09:31 UTC, lowest 4 at 09:00, average 31".

**Rules:** after a file is read, each curve gets its highest, lowest, first, last and average value with times, and up to 60 points over its time. At most 20,000 characters, whole curves only, those that change most first. Files from before only get theirs when one of their settings changes. Editors only.

**How:** it goes into `file_texts` as written by code, in `finish_reading`. The time range is known only after the first pass, so a second one over the local copy fills the points, as the curves of the run page do. Such a row has no person and no model. A reading that is refused or fails deletes it.

**Out:** reading older files again by itself, logs (L1 has their messages), scripts (L4).

**Criteria**

- [ ] A made-up file with one peak has the right value and time in its text, and is found by the name of the curve with that value.
- [ ] Reading it again with another timezone changes the times.
- [ ] A file with 500 curves stays below the length, ends with a whole curve, and says how many are missing.
- [ ] Memory while reading stays within what `quality.md` allows.

**Tests:** `crates/ingest/tests/metrics.rs`, `tests/reading.rs`.

**Files:** `crates/ingest/src/metrics.rs`, `crates/service/src/{reading,metrics,searching}.rs`, `crates/storage/src/{reading,file_texts}.rs`, `docs/pipeline.md`.

## What may collide

| Between | Where | What to do |
|---|---|---|
| L1, L3a and E (release after release) | `ProjectPage.tsx`, `routes.rs`, `en.json` | Each adds a component of its own and one line in the page. Whoever merges second rebases. |
| L4 and D, G, K, H, I | `crates/report/src/{lib,words}.rs`, `AnalysisResult` | The writer has a file of its own and only reads. |
| L1, L3a and what is being built | `crates/storage/src/files.rs` | Small changes in different functions. Rebase. |
| L1 and L2 | `routes.rs`, `searching.rs` | One line each. The second one adds the text of pictures to the search. |
| L4 and D | `CALCULATION` | The next number at the time of the merge. |
| L6 and F (metrics) | `reading.rs`, `metrics.rs` | L6 after F. |
| L1, L2 and J1, J2 | `BoardPage.tsx`, `PanelEvidence.tsx` | J works in the fan. L1 only opens a card from the address, L2 adds one component to the panel. |
| L2, L3a, L4 and anything with a migration | its number | The next free one at the time of the merge. |
| All | `web/src/generated/` | Write them again, never merge by hand. |

## Decided without asking

- Pictures get their text from a direct call, and not through the connected AI. This is the first time that Redthread itself calls a model, before v1. It is one request with one setting, not the built-in AI.
- The operator's setting and the project's switch are both needed. An admin has the switch, because it decides where a client's data goes.
- The switch counts for the whole project, also for pictures on private cards, and says so.
- Older pictures are described one by one, not all at once. A project has few yet, and a count of all would include those on private cards.
- The app shows no price: prices change, and with another address they are unknown.
- A search goes through everything in Rust, without an index. If a project ever gets slow, `pg_trgm` is the next step.
- Agents don't get these texts.
