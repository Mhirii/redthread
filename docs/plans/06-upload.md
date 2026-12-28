# 6. Projects, campaigns, runs, upload and parse results

Status: approved. All pull requests but 4 and 9, which moved to other tasks, are merged or ready.

## Goal

A logged-in person creates a project, a campaign and a run, uploads its JTL and JMX, and sees how Redthread understood them. The files survive a restart, a lost connection and a killed worker.

## Overview

Nine pull requests, built one after the other. **The first two can start now. The next two follow once [task 3's open pull request](https://github.com/Mhirii/redthread/pull/4) is merged.** All four are on the server. The other five wait for drawings or for other tasks.

| # | Pull request | Waits for |
|---|---|---|
| 1 | [Projects, campaigns, runs](#1-projects-campaigns-runs) | Nothing |
| 2 | [Upload and storage](#2-upload-and-storage) | 1 |
| 3 | [Reading the files](#3-reading-the-files) | 2, and the first pull request of task 3 ([number 4](https://github.com/Mhirii/redthread/pull/4), open) |
| 4 | [Installation and dashboard](#4-installation-and-dashboard) | 3 |
| 5 | [Script results](#5-script-results), server | 3, the second pull request of task 3, task 4 |
| 6 | [Pages for projects, campaigns and runs](#6-pages-for-projects-campaigns-and-runs) | 1, pull request 1 of task 8, **drawings** |
| 7 | [New run on the real upload](#7-new-run-on-the-real-upload) | 3, 6, pull request 8 of task 8 (which waits for task 7) |
| 8 | [Parse results page](#8-parse-results-page) | 5, 6, **a drawing** |
| 9 | [Parquet in S3](#9-parquet-in-s3) | 3, task 5 |

**This is too much for one task.** It holds 21 separate pieces, because tasks 1, 2 and 3 moved work here. [Decision 1](#decisions) proposes where to cut. The cuts are approved.

## Decisions

The managing session approved these as recommended on the night of 28 December 2026, as Ahmed had asked it to decide while he slept. They are his to review: 1, 2, 4, 5, 6, 9, 10, 11, 12, 13, and in 7 only the new heavy checks in `scripts/check.mjs`.

**Decided for Ahmed later that night,** also by the managing session and also his to review:

- **3:** `object_store`, behind our own interface. `deny.toml` gets one exception, for `webpki-root-certs` only, with its version and reason. No licence joins the general list, and `chrono` stays inside the library.
- **7, the rest, 8 and 14:** as recommended. They belong to the row "After 6", so task 6 doesn't build them. Nobody makes a tag before Ahmed does.
- **[The questions about undrawn pages](#for-ahmed):** as suggested there, built from the Casebook components that exist. Pull requests 6 to 8 have no drawing, so those are the pages to look at first.

3, 7 and 14 change a written rule.

| # | Question | Recommendation |
|---|---|---|
| 1 | Where to cut? | **Two pieces leave, as rows in `tasks.md`.** Pull request 4 becomes its own row, "After 6: installation and dashboard", because nothing before task 13 needs it. Pull request 9 goes to task 10, the first to read Parquet on the server. Task 6 then ends with the parse results page. If refused, both stay here as planned. |
| 2 | [New closed routes](#routes) | **Approve the 16 listed.** There is **no new public route.** |
| 3 | Which S3 client? | **`object_store`** (MIT or Apache-2.0), behind our own small interface. DataFusion uses the same one, and an upload can be continued by another replica. It has two catches, below the table. |
| 4 | Who can create things? | **Edit** creates projects, campaigns and runs, and uploads. Admin adds nothing here until task 9. |
| 5 | Someone has a role on the workspace and another on the project. Which counts? | **The higher one.** A role on a project alone shows that project and not the workspace, not even its name. |
| 6 | What does a viewer see before publishing exists (task 9)? | **Names of projects and campaigns only.** No run, no file, no result. A run's name can already give something away, and `domain.md` gives viewers no raw files or run-wide data. |
| 7 | A production Compose, an image and two heavy checks change CI and check files | **Approve these changes:** `tag.yml` builds and publishes the image and runs the smoke test, with permission to write packages. `scripts/check.mjs` gets "storage" and "replicas" in the heavy set. `deny.toml` gets the exception below. `pr.yml` doesn't change. |
| 8 | Where is the image published? | **GitHub's registry, private**, like the repo. Only the tag workflow publishes, so nothing is published until the first tag. |
| 9 | An original JMX still holds its passwords. Who can download it? | **Edit and admin,** so every editor of the project, not only the one who uploaded it. Task 11 must never give originals to an agent. |
| 10 | Other files: logs, metrics, screenshots, heap dumps | **Refused before uploading**, with a reason. Tasks 14 to 16 add each kind with its reader. |
| 11 | Biggest upload | **5 GB per file, set in config.** The limit after unpacking stays 20 GB. |
| 12 | How does the page follow progress before live updates exist (task 9)? | **It asks every 2 seconds** while something is being read, and stops after. |
| 13 | A run has no name while its files are being dropped, as drawn | **A run starts as a number in its campaign.** Name and type can be set at once or later. |
| 14 | Grafana is AGPL, which isn't on our list | **Allow it in development only.** It runs from its own image, and we neither ship nor change it. |

**The two catches of `object_store`**

- It brings in `webpki-root-certs` (CDLA-Permissive-2.0), which our licence check refuses. That crate is only used for WebAssembly, so it is never compiled into Redthread. `deny.toml` gets an exception for this one crate. Tried on 2026-12-28: everything else passes. Without the exception, we would write our own HTTP connector.
- It uses `chrono` inside, and `decisions.md` says never `chrono`. It stays behind our interface, as `time` does inside `graphile_worker`. DataFusion brings `chrono` in task 5 anyway.

Not chosen: `rust-s3` fails the licence check twice, and `aws-sdk-s3` passes but is larger and shares nothing with DataFusion.

## In scope

| PR | What | Where |
|---|---|---|
| 1 | Tables, rules, routes, roles on a project, the check on migrations | `crates/core`, `crates/storage`, `crates/service`, `crates/api`, `bins/redthread`, `tests/`, `web/src/generated/` |
| 2 | S3 client, upload in parts, originals, downloads, cleanup of abandoned uploads | The same, `scripts/check.mjs`, `deploy/dev/`, `deny.toml` |
| 3 | The reading job, its results, import settings, trace, metrics, multi-replica test | The same without `deny.toml`, plus `crates/ingest` (as a dependency) |
| 4 | Image, Compose, licences file, smoke test, local Grafana | `deploy/`, `scripts/`, `justfile`, `.github/workflows/tag.yml` |
| 5 | Script tree with counts, unmatched labels, dependencies, included files | `crates/ingest` (cleaning a label), `crates/storage`, `crates/service`, `crates/api`, `web/src/generated/`, `tests/` |
| 6 to 8 | The pages, once drawn | `web/`, `scripts/e2e.mjs` |
| 9 | Parquet written by the job | `crates/analysis`, `crates/storage`, `crates/service` |

Each also touches `Cargo.toml` and `Cargo.lock` for its dependencies, and `docs/` for the [fixes](#docs-to-fix).

### Routes

All closed: 401 without a login, and the same 404 for something hidden as for something that never existed. That includes a viewer asking for a run or a file. Where a viewer sees the project or campaign but may not do something, the answer is 403.

| PR | Route | Role |
|---|---|---|
| 1 | `GET /api/projects`: every project the person can see | View |
| 1 | `POST /api/workspaces/{id}/projects` | Edit |
| 1 | `GET /api/projects/{id}` | View |
| 1 | `GET /api/projects/{id}/campaigns` | View |
| 1 | `POST /api/projects/{id}/campaigns` | Edit |
| 1 | `GET /api/campaigns/{id}` | View |
| 1 | `GET /api/campaigns/{id}/runs` | Edit |
| 1 | `POST /api/campaigns/{id}/runs` | Edit |
| 1 | `PUT /api/runs/{id}`: name and type | Edit |
| 6 | `PUT /api/projects/{id}`: name | Edit |
| 6 | `PUT /api/campaigns/{id}`: name | Edit |
| 2 | `GET /api/runs/{id}`: the run with its files and how far each is | Edit |
| 2 | `POST /api/runs/{id}/files`: start an upload | Edit |
| 2 | `PUT /api/files/{id}/parts/{number}` | Edit |
| 2 | `POST /api/files/{id}/complete` | Edit |
| 2 | `GET /api/files/{id}/download` | Edit |
| 3 | `PUT /api/files/{id}/settings`: import settings, leave out, use anyway, and from 5 which script is the main one | Edit |
| 5 | `GET /api/runs/{id}/script` | Edit |
| 8 | `PUT /api/runs/{id}/script/labels`: which step a label belongs to, or taking that back | Edit |
| 8 | `PUT /api/runs/{id}/script/dependencies`: whether a dependency is real, or taking that back | Edit |

The pages use addresses of the front end, which the server already answers. The licences file is one of the front end's files under `/assets/`.

### 1. Projects, campaigns, runs

- **Tables:** projects, project roles, campaigns, runs. Each row carries `workspace_id`, and who created it and when. A role given by command has no creator, only a time.
- **Names:** 1 to 200 characters. A project's name is unique in its workspace, because the command below and "type the name to confirm" in task 9 need that.
- **A run** has a number in its campaign, an optional name, and an optional type: baseline, load, stress, scalability or other. Two people creating one at once get different numbers.
- **Roles on a project:** `redthread user set-role <email> <workspace> <role> --project <name>`. By command, like all roles in v0.
- **IDs:** `ProjectId`, `CampaignId`, `RunId`, `FileId`. Task 7 already has the last three on its branch. Whichever merges second drops its copy.
- **Migrations:** a test takes the migrations on `origin/main`, checks that this branch changed none of them, fills every table, then applies the new ones and finds every row again.

Done when:

- [x] A person with edit creates a project, a campaign and a run. One with view gets 403 for each.
- [x] A role on one project shows that project only: no other project, and no workspace name or ID.
- [x] The higher of the two roles counts, in both directions.
- [x] A viewer gets the same 404 for a real run as for an unknown one, and no answer to a viewer holds a run's name or number, or how many runs there are.
- [x] Every new route is in the every-route test, called without a login and from another workspace.
- [x] Twenty runs created at the same time get the numbers 1 to 20.
- [x] Changing an old migration, or adding one that fails on filled tables, fails `just check`.

### 2. Upload and storage

- **S3 settings:** address, region, bucket, credentials, path-style. The names the worktree scripts already write. Credentials have no command-line flag.
- **Upload in parts** of 8 MiB. Which parts have arrived is in Postgres, so any replica takes the next one. After a lost connection, the page asks for the run and sends only the missing parts. Sending a part twice is harmless.
- **Memory:** one part per request, and a limited number at once per server. A part that sends nothing for 60 seconds is dropped.
- **Finishing** checks that every part is there and that the size is as announced. It can be asked twice:
  1. S3 puts the parts together. If an earlier try already did, the finished file with the announced size is enough.
  2. One transaction then marks the file as uploaded and, from pull request 3 on, queues its job. A second request finds it done and changes nothing.
- **Limits:** the announced size and the received size are both checked. JTL as in decision 11, JMX 50 MB.
- **Kinds:** JTL or JMX, plain, gzip or a ZIP with one file, as task 3 reads them. The name decides at the start, the content decides when it is read.
- **Per file:** the injector it came from, if given, and a clock offset of zero. Nothing changes the offset before v1.
- **Identical files are stored once per project.** Never across projects, or deleting one would break another. The hash is only known once the file is read, so pull request 3 does this: under a lock, the second file points to the first one's object, and its own is deleted afterwards. A download or a job that finds its object gone looks it up once more.
- **Keys** start with the project's ID, so task 9 can delete everything of a project. They never hold a name.
- **Downloads** are always attachments, never pages, whatever the name or content.
- **Abandoned uploads** are deleted after 7 days without a new part, set in config, by the hourly cleanup.
- **When S3 is down,** login and the rest keep working. `/readyz` still checks only Postgres.

Done when:

- [x] A file uploaded in parts, in any order and over two servers, comes back identical.
- [x] An upload stopped halfway continues with only the missing parts.
- [x] Finishing twice, or again after the server died between S3 and Postgres, gives one file, and from pull request 3 on one job.
- [x] A file above the limit is refused at the start, and also when its announced size was a lie.
- [x] Peak memory of the server for a 2 GB upload is at most 20% above that for a 200 MB one.
- [x] An HTML file named `.jtl` is downloaded as an attachment, with `nosniff` and without its own content type.
- [x] The same storage tests pass on RustFS and on SeaweedFS.
- [x] An abandoned upload leaves nothing in S3 or Postgres after the cleanup.
- [x] No file name, S3 key or credential is in a log, metric, trace or error.

### 3. Reading the files

- **One job per file**, holding IDs only.
- **How it runs:** the file goes from S3 to a temporary file, because ZIP needs that, then through task 3's reader, off the async threads. That file has no name, so it is gone when the process ends, and two workers on one machine can't touch each other's. Its folder is set in config.
- **Stored per file:** its state (uploading, waiting, reading, read, refused, failed), how far it is, and for a JTL what task 3 returns:
  - rows, nested results, broken lines with the first line numbers, cut off or not
  - missing columns, format, encoding, time format, guessed timezone
  - first and last time, which the job works out from the rows
- **Refused** means the file is the problem. The answer has a code, the line, the column and the limit, never text or content. The page makes the sentence, as for all errors.
- **Failed** means we are the problem. After 5 starts it is shown as failed. Saving the settings starts it again. We count the starts ourselves, in the file's row and before reading, because the queue gives a try back when a worker dies. A polite stop doesn't count.
- **Import settings per file:** timezone, order of day and month, whether `timeStamp` is the start or the end, and continuing despite broken lines. They can be given with the upload or changed later, which reads the file again.
- **Leave it out / use it anyway**, as drawn on New run. A file left out stays stored and counts for nothing.
- **The same file twice in one run** is refused as a duplicate, because every request would count twice.
- **Stopping a worker** interrupts the reading and gives the job back. It is never stored as a damaged file. A late result of an older reading never replaces a newer one.
- **Limits from task 3** become settings: 20 GB unpacked, 50 MB for a JMX, 100 levels, 10 MB per value.
- **Trace:** the job continues the trace of the request that finished the upload, with a span for downloading, reading and storing.
- **Metrics:** lines read per second, bytes read, files by outcome, jobs waiting, S3 calls with their duration.
- **Multi-replica test:** two servers behind plain round-robin and two workers, as real processes. Upload in parts, kill a worker while it reads, and compare the results with a run that wasn't disturbed. Task 9 adds two people editing one board, since there is no board yet.

Done when:

- [x] Both scenarios of `testgen`, uploaded over HTTP, end as read, with the row counts `testgen` wrote.
- [x] Every messy and hostile file of `testgen` ends as read or refused with its own code, and never as failed.
- [x] A file with 2% broken lines is refused, and read after "use it anyway".
- [x] Changing the timezone moves the first and last time, and removes the guessed mark.
- [x] A killed worker's file is read by another one, with the same result, and exactly once in the totals.
- [x] A file whose job kills its worker 5 times shows as failed, and isn't tried again.
- [x] A worker stopped while it reads a plain, gzip or ZIP file leaves the file waiting, never refused.
- [x] Changing the settings during a reading ends with the result of the new settings.
- [x] While a 2 GB file is read, `/readyz` answers within 1 second and the job isn't taken by another worker.
- [x] Two identical files in a project leave one object in S3, and both can be downloaded.
- [x] One trace covers the request and the whole job, across two processes.
- [x] A planted secret, label, address and file name appear in no log, metric or trace.

### 4. Installation and dashboard

- **Image:** one, with the release binary and the front end, not run as root. The WebAssembly part of task 8 joins the build when it exists.
- **Compose** in `deploy/`: Redthread in `all` mode, Postgres, RustFS 1.0 or later. Versions are pinned. RustFS has no published port. Compose refuses to start until every password and key is set, so no default one can stay.
- **The bucket** is created by a one-time step in Compose. With another S3 service, the operator creates it.
- **Licences file:** made at build time from the Rust and npm packages and the typefaces, by `cargo-about` (MIT or Apache-2.0, a tool) and a script of ours. The link on the About page needs pull request 2 of task 8.
- **Smoke test,** in the tag workflow and by hand with one command: start Compose on an empty machine, create a person with the commands, log in, upload the synthetic JTL and JMX, and wait until both are read.
- **Local Grafana:** one container in the development Compose file, started only when asked for, with one ready dashboard: requests, errors and duration per route, jobs waiting and their time, lines per second, S3 calls.
- **`README.md`:** how to install, and what to back up in which order, as `architecture.md` asks until backup exists.

Done when:

- [x] With only Docker and the settings file, `docker compose up` gives a Redthread one can log in to. Shown in part 2 of the [installation plan](after-06-installation.md).
- [x] The smoke test passes here, and the same script is in the tag workflow. The first real tag proves the workflow itself. Shown in its part 4.
- [x] Starting with a missing password fails and names it. Shown in its part 2.
- [x] RustFS can't be reached from outside Compose. Shown in its part 2.
- [x] Every package in both lockfiles that ships is in the licences file. A test compares them: `scripts/licences.test.mjs`.
- [ ] After uploading a run in development, every panel of the dashboard shows data.

### 5. Script results

- A JTL is matched with the script of its run, by one job per run. When a file of the run changes, its JTLs are read again.
- **Which script is the main one:** the one no other script includes. If several are left, the run says so and a person chooses, in the settings of a file.
- **Included JMX files** are taken only from the files of the run, by file name. A missing one is listed with the element that asks for it.
- **Stored per run:** the tree with matched and guessed rows per element, unmatched labels with their count and reason, load model, assertions, and from task 4 the variables, dependencies with their check, and script gaps. In S3 as one file, because its size goes from a few kB to many MB.
- **Several JTLs** of one run are added up in one tree.
- **Tokens in labels** are removed before anything is stored. Task 3 left this to whoever stores them first.

Done when:

- [x] For both scenarios, the answer of the route equals the truth `testgen` wrote: tree, counts per element, unmatched labels, dependencies.
- [x] The JTL first and the JMX second gives the same result as the other way round.
- [x] Two JTLs of two injectors give the sum of both.
- [x] A script with an included file gives the full tree with that file, and names the missing one without it.
- [x] A label such as `/x?token=abc` is stored without its token.

### 6. Pages for projects, campaigns and runs

**Nobody drew these pages.** They are built from the Casebook components of task 8, with the [suggested answers](#for-ahmed). Look at them first.

| Page | Filled | Empty | With view |
|---|---|---|---|
| `/projects`, the first page after login | Each project with its number of campaigns, the date of its last run, and its workspace when there are several | "No projects yet" and the form | The names, without the date and without buttons |
| `/projects/{id}` | Its campaigns | The same | The names, which open nothing yet, and a line that says why |
| `/campaigns/{id}` | Its runs: name, number, type, date, state of the files | The same | Not found |
| `/runs/{id}` | Name and type. The files come with pull request 7 | | Not found |

- Projects and campaigns are renamed in their row, and a run on its page.
- The sessions page stays, linked from the projects page.

Done when:

- [x] A project, a campaign and a run are created, named and found again after a reload, by keyboard alone.
- [x] A name that is taken says so next to the field.
- [x] Someone with view sees what the table says and can change nothing. Someone without any role is told so.
- [x] The accessibility check finds nothing on any of the pages, filled or empty.
- [x] Playwright runs all of it in three browsers.

### 7. New run on the real upload

- **Built here:** the empty and the reading page. The ready one is in task 8. It is drawn: files on the left with their progress and what was read from them, and what was guessed on the right. The run's name and type are on top of the right side.
- **Hidden until they are real:** the four big numbers, phases, SLAs, "Different from Stress" and "Put it on the board". They need detection and the board, in tasks 5, 9 and 10. `product.md` forbids showing made-up results next to real ones.
- Logs, metrics and heap dumps aren't asked for, because only JTL and JMX can be read so far.

Done when:

- [x] A synthetic JTL and JMX dropped on the page are uploaded, read and shown, in three browsers.
- [x] Reloading the page during the reading shows where it is. Reloading during the upload asks for the file again and sends only what is missing.
- [x] A login that expires during a long upload doesn't stop it.
- [x] Each refused file of `testgen` shows a sentence that says what is wrong, where, and what to do.
- [x] The page loads nothing from the fake backend, and the hidden parts aren't in it.

### 8. Parse results page

A page of its own, `/runs/{id}/script`, opened from a file on New run. It shows everything stored by pull requests 3 and 5: first what is worth a look, then the script as a tree, with everything known about the chosen step beside it. Long trees use TanStack Virtual (MIT), already chosen in `frontend.md`.

- **Correcting a guess,** promised in `script-model.md`: a label that fits no step or several can be given to one, and a guessed or contradicted dependency can be confirmed or refused. Both can be taken back. The server keeps who said it, and puts the script and the results together again.

Done when:

- [x] For both scenarios, the page shows the right user actions, nesting and dependencies, checked against `testgen`.
- [x] Guesses are marked, and unmatched labels, broken lines and missing columns are listed with their count.
- [x] In a tree of 5,000 elements only the visible rows are in the page, and every element can be reached by keyboard alone.
- [ ] Ahmed uploads a real pair himself and says whether it is right. This ends phase 1. No session sees that data.

### 9. Parquet in S3

The job writes the samples as Parquet, in the form task 5 chooses, next to the originals. Labels, addresses and messages are cleaned of tokens first, as in pull request 5. Local copies are a cache with a size limit that can be lost at any time. Criteria are written when task 5 is merged.

## For Ahmed

**To draw or describe.** Every screen needs: how it looks filled, empty, and what a person with view sees.

| Screen | What it has to hold | Questions, with my suggestion |
|---|---|---|
| **Projects** | Projects you can see, a way to create one | 1. What opens after login: the list, or your last campaign? *The list.* |
| | | 2. Is the workspace shown when you have only one? *No.* |
| | | 3. Besides the name, what does a project show? *Number of campaigns, and the date of the last run, which viewers don't see.* |
| **Campaigns** | Campaigns of a project, a way to create one | 4. A page of its own, or inside the projects list? *Its own page.* |
| | | 5. Clicking a campaign opens the board. Where are its runs listed? *On a page of their own, reached from the top bar.* |
| **Runs** | Number, name, type, date, state of its files | 6. New run drops files first. Where do you give the name and type? *At the top of New run, filled in with a guess, editable.* |
| | | 7. Can a project, campaign or run be renamed? The docs don't say. *Yes, all three.* This plan only covers runs. A yes adds two routes to pull request 6. |
| | | 8. A run uploaded by mistake: delete it, or only leave its files out? The docs only delete whole projects. *Delete it, as a new task.* |
| **Parse results** | Script tree with counts, guesses, unmatched labels, load model, assertions, dependencies, missing columns, broken lines | 9. A page of its own, or part of New run? *Its own, opened from a file on New run.* |
| | | 10. What comes first: the tree, or the problems? *The problems, then the tree.* |
| | | 11. How is a dependency shown: lines in the tree, or a list on the selected request? *A list.* |
| | | 12. Can a person correct a wrong match here? The docs say guesses are easy to correct, but no task builds it. *Not in v0.* |
| **New run**, drawn | Timezone and day order of a JTL | 13. In the box "Guessed for you", like the log's timezone? *Yes.* |
| | | 14. "Zipped is fine too": one ZIP with the whole test in it? Today a ZIP may hold one file. *One file for now.* |
| **Settings** | Nothing from task 6 | 15. Nothing to draw for this task. The theme picker comes first, after task 12. |
| **Members** | Nothing from task 6 | 16. Nothing to draw for this task. It is task 22. |

## Everything task 6 brings

| Line | From | PR |
|---|---|---|
| Upload | `tasks.md` | 2, 7 |
| Parse results view | `tasks.md` | 5, 8 |
| Projects, campaigns and runs | Task 2 | 1, 6 |
| Roles on a project | Task 2 | 1 |
| S3 client | Task 2 | 2 |
| Storage tests on RustFS and SeaweedFS | Task 2 | 2 |
| Container image, published | Tasks 1 and 2 | 4 |
| Production Compose | Tasks 1 and 2 | 4 |
| Licences file, linked from the About page | Tasks 2 and 8 | 4 |
| Smoke test with an upload | Tasks 1 and 2 | 4 |
| Full multi-replica test | Task 2 | 3. The part that edits a board goes to 9. |
| A trace that follows a job | Task 2 | 3 |
| Local Grafana stack and dashboard | Task 2 | 4 |
| Migrations apply to the previous version | Task 2 | 1 |
| Upload size limit | Task 3 | 2 |
| Import settings | Task 3 | 3, 7 |
| Included JMX files | Task 3 | 5 |
| Originals in S3 | Task 3 | 2 |
| Parquet in S3 | Task 3 | 9 |
| Parsing job, its span and metrics | Task 3 | 3 |
| New run connected to the real upload | Task 8 | 7 |

Smaller lines that sit in the plan of task 3 and in the docs:

| Line | PR |
|---|---|
| Unmatched labels, broken lines and missing columns shown | 3 and 5 store them, 7 and 8 show them |
| Button to continue above 1% broken lines | 3, 7 |
| Uploads served as downloads | 2 |
| Limits set in config, ZIP on local disk first, off the async threads | 3 |
| Tokens removed from labels before they are stored | 5 |
| Identical files stored once, injector and clock offset per file | 2, 3 |
| `workspace_id` on every table | 1, 2 |
| "Every action is recorded under the right person" | Created by, on each row: 1, 2 |
| Phase 1: a real pair shows the right actions, nesting and dependencies | 8 |

## Out of scope

| Not here | Done in |
|---|---|
| Aggregates, phases, SLA checks, detection, `anonymize` | Task 5 |
| Setting SLAs, and copying them from the last campaign | Task 10 |
| "These runs have different scripts" when comparing | Task 10 |
| Banishing and obliterating, `visible_to`, publishing, the leak test, live updates | Task 9 |
| The run filter on the board | Tasks 8 and 9 |
| The same actions through MCP | Task 11 |
| JMeter logs, metrics CSV, screenshots | Tasks 14, 15 and 16 |
| Members page, giving roles in the app | Task 22 |
| Measuring the clock offset, renamed labels, script differences | v1 |

## Not in the docs

What I added because the rest doesn't work without it:

- Deleting abandoned uploads, or S3 fills up with parts nobody can see.
- Refusing the same file twice in one run.
- A limit on parts at once and a time limit per part, because each holds memory.
- A run without a name or type, which the drawing of New run needs.

## Tests

| Test | What it proves | PR |
|---|---|---|
| Every route, from another workspace and with too low a role | No route shows or changes what it shouldn't | 1, then each |
| Roles, all pairs of workspace and project role | The higher one counts | 1 |
| Migrations on the previous schema with data | An update loses nothing | 1 |
| Storage tests against two S3 servers | Changing the S3 service really works | 2 |
| Upload: order, repeats, gaps, lies about size, finishing twice, two servers | Nothing is lost or mixed up | 2 |
| Memory for 200 MB and 2 GB, uploading and reading | It doesn't grow with the file. Measured by hand, noted under Evidence. | 2, 3 |
| Every file of `testgen` through the whole path | The product treats files as the parser does | 3 |
| Two servers, two workers, one killed | No work is lost or done twice | 3 |
| A job that kills its worker every time, and a worker stopped politely | It ends after 5 starts, and a stop never looks like a damaged file | 3 |
| Marked names, labels, secrets and addresses in telemetry | IDs only | 2, 3, 5 |
| Trace across two processes | One trace from request to result | 3 |
| Smoke test | A clean install works | 4 |
| Licences file against both lockfiles | No notice is missing | 4 |
| Script results against `testgen` | What is stored is what happened | 5 |
| Playwright in three browsers, with `axe` | The pages work, by keyboard too | 6, 7, 8 |

**Changed tests:** `routes.rs` gets a case per new route, as it demands. `binary.rs` starts the server with S3 settings. No expected result changes.

## Checks

- `just check` before each push, `just merge-check` on the last commit of each pull request.
- **S3 in tests:** the fast set and GitHub use the in-memory store of `object_store`. The real servers are in the heavy set, as `quality.md` says. So GitHub needs no new container and hardly more minutes.
- **New in the heavy set:** "storage", with RustFS and SeaweedFS from the development Compose file, and "replicas".
- Each pull request gets a review by a fresh Opus session (extra high) and QA by Opus (high), as ordered for this task.

## Steps

One pull request at a time. The branch is `upload`, then one branch per pull request.

1. Approval of this plan, and the decisions written into `tasks.md` and `decisions.md`.
2. Pull request 1: IDs and tables, migration check, roles, routes with their tests, command.
3. Pull request 2: S3 client with its tests on both servers, then parts, finishing, downloads, cleanup.
4. Pull request 3, once task 3's first is merged: job and states, results, settings, trace and metrics, multi-replica test.
5. Pull request 4, or its own row after decision 1: image, Compose, licences, smoke test, dashboard.
6. Stop after each pull request and report. The rest waits, as in the [overview](#overview). Before each of 5 to 9, this plan is completed with what the drawing or the other task settled, and approved again.

## Risks and assumptions

**New dependencies.** Versions and licences read from crates.io on 2026-12-28. Approving this plan approves them.

| For | Package | Licence |
|---|---|---|
| S3 | object_store 0.14 | MIT or Apache-2.0 |
| Passing on bytes, already in the lockfile through others | bytes 1, futures-util 0.3 | MIT; MIT or Apache-2.0 |
| Temporary files | tempfile 3 | MIT or Apache-2.0 |
| Tool: licences file | cargo-about 0.9 | MIT or Apache-2.0 |
| Test container: second S3 server | SeaweedFS | Apache-2.0 |
| Development container: Grafana stack | grafana/otel-lgtm | Apache-2.0, holds Grafana under AGPL-3.0 |

**Assumptions**

- `object_store` sends parts one by one with an upload ID we keep, so another replica can go on. Read in its docs, not tried yet. It is the first step of pull request 2.
- The reader of task 3 can be stopped from outside through the file it reads, and tells how far it is the same way: we wrap the file, count what is read, and return an error to stop. Read in its code, not tried.
- A client gets view on a project and no role on the workspace. A colleague can also have a role on one project only, and then doesn't see the workspace either.
- Creating the bucket needs a small extra container, because `object_store` can't do it and I found no RustFS setting for it.

**Main risks**

- **A file that kills the worker**, for example by using too much memory, would be tried again and again, because the queue doesn't count a try whose worker died. That is why we count the starts ourselves.
- **Disk space of a worker.** Each job needs room for the uploaded file, up to 5 GB, and a worker runs 4 at once. The installation notes say so. A full disk ends as failed, not as refused.
- **Same types as task 7.** Three IDs exist on both branches until one is merged.
- **Pages without drawings.** If the answers come late, phase 1 can't end, although the server part is finished.

### Docs to fix

In the pull request that settles each one.

| Where | Fix | PR |
|---|---|---|
| `tasks.md` | Status, what decision 1 moves, task 8 no longer waiting for all of task 6, and the board part of the multi-replica test in task 9 | 1 |
| `domain.md` | Which role counts, project roles, what a viewer sees before task 9, runs without a name. Identical files are stored once per project. | 1, 3 |
| `architecture.md` | `set-role --project`; how an upload works; `object_store`; local disk also holds a file while it is read | 1, 2, 3 |
| `decisions.md` | One line per approved decision, and `chrono` only inside other libraries | The one that uses it |
| `pipeline.md` | Upload limits, states of a file, import settings per file | 2, 3 |
| `quality.md` | S3 in memory for the fast set, how the migration check works, and that Ahmed uploads a real pair himself at the end of task 6 | 1, 2, 8 |
| `development.md` | How to start the local Grafana | 4 |

## Evidence

Filled in per pull request.

**Pull request 1**

| Done when | Proven by |
|---|---|
| Edit creates, view gets 403 | `projects.rs`: `edit_creates_and_view_does_not` |
| A role on one project shows only that one | `projects.rs`: `a_role_on_one_project_shows_only_that_project`. `binary.rs` does it with the real command. |
| The higher role counts | `projects.rs`: all nine pairs of roles |
| A viewer learns nothing about runs | `projects.rs`: every answer is the same, byte for byte, before and after two runs exist |
| Every new route is in the every-route test | `routes.rs`: nine new cases |
| Twenty runs at once get 1 to 20 | `projects.rs`: `runs_created_together_get_different_numbers` |
| A bad migration fails `just check` | `migrations.rs` |

Twelve faults were planted by hand, one at a time, and the tests caught each: an old migration edited, a new column without a value, a migration that deletes rows, one that erases values, one that refuses two campaigns with the same name, a table without sample rows, a client learning the workspace, a viewer told 403 for a run, the lower role counting, the workspace shown to a guest, run numbers counted without a lock, and runs listed for a viewer. A correct migration that adds rows and a column passes.

A code review and QA on the real program found no wrong access and no lost data. QA also updated a database of the version before this one, with three new servers starting at once while the old one kept running: everyone stayed logged in.

**Pull request 2**

| Done when | Proven by |
|---|---|
| Any order, over two servers, comes back identical | `files.rs` in memory; `binary.rs`: `a_file_goes_through_two_servers_and_s3`, with two real processes on each storage |
| A stopped upload continues with the missing parts | `files.rs` |
| Finishing twice, or after a server died in between, gives one file | `files.rs` |
| Too big is refused, at the start and when the size was a lie | `files.rs`, and the unit tests of `api/src/files.rs` |
| Peak memory for 2 GB at most 20% above 200 MB | Measured by hand on 28 December 2026, release build, 8 parts at once, RustFS: 107 MiB for 200 MB, 115 MiB for 2 GB, download included. 33 MiB when idle. |
| An HTML file named `.jtl` is an attachment | `files.rs` |
| The same tests on RustFS and SeaweedFS | `node scripts/storage.mjs`, in the heavy set |
| An abandoned upload leaves nothing | `files.rs` |
| No name, key or credential in a log, metric, trace or error | `binary.rs`, same test |

Twelve faults were planted by hand, one at a time, and the tests caught each: a part sent without a claim, a failed part that keeps its claim, a claim that never ends, missing parts ignored, an earlier try forgotten, a short part accepted, abandoned files still visible, a cleanup that leaves the file, a cleanup that is too eager, a download with its own type, a viewer told 403, and a limit off by one.

The code review found no lost or mixed-up data and no wrong access. Fixed: a browser test that couldn't start its server any more, the limit of 8 parts in memory when senders hang up, and the span of a part cut off from its request.

QA on the real program found one serious mistake: **the hourly cleanup never ran**, also not for old sessions since task 2, because its line in the schedule had no payload. Fixed, with a test that reads the real line. Also fixed: a download that breaks off is now in the log, and a refusal of S3 names the settings to look at. Everything else held: uploads continued on another server and after `kill -9`, S3 down, wrong keys, and names in three browsers.

**Decided for Ahmed** while building:

- **A server claims a part in Postgres before sending it to S3.** Otherwise, two copies sent at once could leave S3 and Postgres with a different one, and the upload could never finish. A claim ends after 2 minutes, in case its server died.
- **`results.zip` and `.csv` are refused**, because the name doesn't say what is inside. `results.jtl.zip` works.
- **The S3 settings are required to start,** for all three modes. The bucket must exist.
- **S3 gets two minutes per request and three more tries.** When it is down, the answer comes within seconds.
- **Path-style addresses are the default,** because RustFS and SeaweedFS use them.

**Pull request 3**

| Done when | Proven by |
|---|---|
| Both scenarios are read, with the right number of rows | `reading.rs`: `both_scenarios_are_read_whole` |
| Every messy and hostile file is read, or refused with its own code | `reading.rs`, two tests over all files of `testgen` |
| 2% broken lines: refused, then read anyway | `reading.rs` |
| The timezone moves both times and removes the guessed mark | `reading.rs` |
| A killed worker's file is read by another one, once, with the same result | `node scripts/replicas.mjs`, in the heavy set |
| A file that kills its worker 5 times is failed | `reading.rs` |
| A stopped worker leaves a plain, gzip or ZIP file waiting | `reading.rs` |
| New settings during a reading win | `reading.rs`: `a_late_result_never_replaces_a_newer_one` |
| `/readyz` answers within a second during a 2 GB file, and the job stays | Measured by hand on 28 December 2026, release build, RustFS: 84 ms at worst, 17.8 s for 2 GB. Peak memory 111 MiB for 200 MB and 119 MiB for 2 GB, so it doesn't grow with the file. |
| Two identical files leave one object, and both can be downloaded | `reading.rs` |
| One trace over the request and the job, in two processes | `binary.rs`: `a_file_goes_through_two_servers_and_s3` |
| No planted secret, label, address or name in telemetry | `binary.rs`, same test |

Twelve faults were planted by hand, one at a time, and the tests caught ten. One missed fault showed that nothing checked the last time of a run: a test now does. The other removed a check that could never matter, and the check is gone.

The code review found one serious mistake: **a refused file blocked its own correct copy.** JTL results sent as `.jmx` were refused, and the same file sent again as `.jtl` was then refused as a duplicate. Fixed, with a test. Also fixed: a file that kills its worker 5 times is now in the log and in the metrics, and a `TEMP_FOLDER` that can't be written to stops the start.

QA on the real program found no failure in twenty kinds of files, killed and stopped workers, S3 away and back, and settings changed halfway. Fixed: the pauses of a transaction at the very end were missing from the last time.

**Decided for Ahmed** while building:

- **A file is first copied to the worker's disk,** then read. ZIP needs that, and a slow S3 then can't stall the reader.
- **A copy in another run of the same project is fine** and shares the stored file. A copy in the same run is refused.
- **When S3 is down, a file is tried again after 10 seconds, then 1, 5 and 30 minutes.** The queue's own waits would have given up after 90 seconds, and someone would have had to save the settings of each file.
- **A copy of a refused file is read.** A copy of a file that was left out is still refused, because that one can count again at any time.
- **Saving the settings of a failed file tries again,** also when nothing changed. A separate button needs no route of its own.
- **The server also creates the queue's tables,** because it adds jobs before any worker has run.

**Pull request 5**

| Done when | Proven by |
|---|---|
| Both scenarios give the truth of `testgen` | `script_results.rs`: `both_scenarios_give_what_happened`. The dependencies are compared with the list written by hand in task 4. |
| The order of the uploads changes nothing | `script_results.rs` |
| Two JTLs give the sum of both | `script_results.rs`: `several_results_add_up` |
| An included file completes the tree, and is named when missing | `script_results.rs`: `included_files_come_from_the_run` |
| A label is stored without its token | `script_results.rs`, and `labels_are_counted_without_their_credentials` in `redthread-script` |
| Only those with edit get the answer | `script_results.rs`: `only_editors_get_the_answer` |
| No planted name, label or request in telemetry | `binary.rs`: `a_file_goes_through_two_servers_and_s3` |

Twelve faults were planted by hand, one at a time, and the tests caught nine. The other three showed that nothing told a guess from a match, noticed an answer worked out while a file was still being read, or checked that a failed file asks for a new answer. Tests now do all three.

The code review found labels counted before their tokens were removed, a session ID left in the path of a label, uploads left in S3 when a file changed at the wrong moment, a missing file that wasn't named, and an old include that won over its corrected copy. All are fixed, with a test for each except the uploads left in S3.

QA with the real program compared every number with its own count, for both scenarios, every order of uploads, two and three JTLs, includes, a killed worker and S3 away and back. It found that two people choosing the main script at the same moment could get an error, and that a JTL could be chosen as one. Both are fixed and tested.

**Decided for Ahmed** while building:

- **The results are read a second time** for the script, by a job of its own. Doing both at once would only work when the script comes first, and would read everything again whenever a script changes.
- **While a new answer is worked out, the old one stays,** marked as waiting.
- **At most 1,000 different unmatched labels** are listed, the first ones in the file. The rest is only counted.
- **Of two included files with the same name, the newer one counts,** so uploading a corrected one is enough.
- **A file that fails for good doesn't stop the others.** The answer then comes from the files that could be read.

**Pull request 6**

| Done when | Proven by |
|---|---|
| Created, named and found again by keyboard alone | `projects.spec.mjs`: `a project, a campaign and a run are made with the keyboard alone` |
| A taken name says so next to the field | `projects.spec.mjs`: `a name is changed in its row, and a taken one says so` |
| Someone with view changes nothing, someone without a role is told so | `projects.spec.mjs`, two tests, and `projects.rs` for the server |
| Accessible, filled and empty, in three browsers | `projects.spec.mjs`, in every test |
| The list of runs counts files by state | `files.rs`: `the_list_of_runs_counts_their_files` |
| What someone types survives a break in the network and a colleague's change | `projects.spec.mjs` |

Eleven faults were planted by hand, one at a time, and the tests caught eight. One missed fault removed a check that could never matter, and the check is gone. Tests now catch the other two: the date of the last run with several runs, and the focus after a refused name.

The code review and QA, on their own, found the same serious mistake: **saving the name of a run silently undid the type a colleague had just set.** The form now sends only what this person changed, together with what the server said last. Also fixed, with tests: a short break in the network replaced the page and what was typed, someone with view got a useless "Try again" instead of "Not found", the focus jumped to the title when a name changed, "Try again" took several presses, and long words broke the layout of a small window. Fixed without a test of their own: the loading screen flashed on quick answers, a name could be kept while the new one was already being saved, and a renamed campaign first showed its old name.

**Decided for Ahmed** while building:

- **The projects page opens after login** instead of the sessions. The demo boards are linked from it until campaigns have a board.
- **Someone with view sees how many campaigns a project has,** and can't open one until publishing exists.
- **A run without a name is called "Run 1"** everywhere, and its name can be emptied again.
- **Runs are listed in the order of their number,** as on the board.

**Pull request 7**

| Done when | Proven by |
|---|---|
| Dropped, uploaded, read and shown, in three browsers | `new-run.spec.mjs`: `a script and its results are dropped, uploaded, read and shown` |
| Reload during the reading, and during the upload | `new-run.spec.mjs`: `a reload during the reading shows how far it is` and `an upload that stopped goes on with what is missing`, which sends only the second of three parts |
| A login that expires during the upload | `new-run.spec.mjs`: `a login that expires during the upload doesn't stop it`, with three parts of up to 8 MiB, ten times in each browser |
| Each refused file says what is wrong, where, and what to do | `run.test.tsx` checks the sentence of every refusal code, and the server tests of pull request 3 give each file of `testgen` its code. Three of them go through the browser. |
| Nothing from the fake backend, and no hidden part on the page | The page's queries only use the real API. The parts aren't built. |

Fourteen faults were planted by hand, one at a time. The tests caught eight at first. Tests now catch the other six too: a different file with the same name, the browser's question before closing, the moment a file counts as sent, asking until the script is put together, dropping in a real browser, and the timezone of whoever looks.

The code review found two serious mistakes, both fixed and tested: **"Send the rest" sent parts again that the server already had,** and **what someone typed about a run was gone when the first file arrived.** It also doubted the login test, which only used a tiny file. With whole parts it did fail in Safari's engine: the server refuses a part before it has read all of it, and Safari then waited ten minutes for the rest of that refusal. Fixed too: a small file waited behind all of a big one, a half-sent file couldn't be left out, someone else's upload was called stopped, and nothing showed which script is the main one. Four faults planted in these fixes were all caught.

QA in a browser sent all 37 refused files of `testgen`, a file of 900 MB, uploads with a break in the connection, and the page at 390 px. It found nothing that loses results. Fixed: a file with an unclear date couldn't be left out, an empty ZIP got the wrong advice, a file that wasn't taken stayed listed after it was chosen again, and a run with files didn't show that more can be dropped on it.

**Decided for Ahmed** while building:

- **The form about the run shows before the first file too,** so a run can be named early. The drawing only has the drop area there.
- **"Drop the results and the script here"** instead of the drawn "Drop everything from the test here", until logs and metrics can be read.
- **After a choice between several scripts,** the chosen one says so, and the others keep a button to change it.
- **The main script is asked for with name and size,** since two versions often have the same name.

**Pull request 8**

| Done when | Proven by |
|---|---|
| Both scenarios, against `testgen` | `script.spec.mjs`, one test per scenario, which compares user actions, nesting and dependencies with the truth that `testgen` writes |
| Guesses marked, the rest listed with its count | `script.spec.mjs`, in the same tests, and `a label is given to a step by hand, and taken back` |
| 5,000 elements by keyboard alone | `script.spec.mjs`: `a script with 5,000 steps` |
| Corrections, and taking them back | `script_results.rs`: `a_person_says_where_a_label_belongs`, `a_person_says_whether_a_dependency_is_real`, `a_choice_stays_in_its_thread_group`, `a_choice_belongs_to_one_version_of_the_script`, and two tests in the browser |
| A real pair | Only Ahmed can do this, by uploading one himself. |

Seventeen faults were planted by hand, one at a time, and the tests caught thirteen. Tests now catch the other four too: credentials in a corrected label, guesses in several files, the focus after "Show more", and closing what is around the chosen step.

The code review found four places where the page could say something wrong, all fixed and tested: **correcting one guess moved every row of that label,** also in other thread groups and without saying so; results stored before this pull request broke the page; "Every row fits" showed when there were no rows; and "There is no script here yet" showed for a script that was refused or still being read. Fixed too: the button of a correction looked unused until the new results came, the focus jumped to the top of the page, the number of guessed rows was too low with many labels, and an answered dependency hid what the results say.

QA compared every number, the nesting and the dependencies of both scenarios with the files, and placed renamed labels by mouse and by keyboard. The numbers were right everywhere. Fixed, with tests: a file that ends in the middle of a line had one broken line too many, the names in a small window had almost no room and the missing columns stuck out of it, a file that is only half here was not mentioned, a load the script leaves empty showed nothing, and Firefox lost sight of the chosen step at the end of a long tree.

**Decided for Ahmed** while building:

- **Nobody drew this page.** It uses the Casebook components: what is worth a look first, then the tree with the chosen step beside it.
- **Every file that was read links to it,** the results too, because one page shows a run's script and its results together.
- **A correction belongs to one version of the script.** Another version of the file starts without it. More results or included files keep it.
- **The chosen step isn't in the address,** so a link always opens the page at its start. It changes with every arrow key, and Safari limits how often a page may change its address.
- **Choosing a step counts for the whole label,** except for rows that fit a step in another thread group. The page says so where the step is chosen.
- **Two closed routes** save the corrections. Both need edit, as every change to a run does.

## Noticed, not done

- **Each correction reads all results of the run again,** although a changed dependency moves no row. On big files the page takes a while to follow.
- **Labels that come from a name with a variable** have to be placed one by one.
- **The bar of an upload** only moves when a part of 8 MiB has arrived, so on a slow line it stands still for a while. The bar of the reading mostly jumps from 0 to the end, because a worker rarely says how far it is.
- **The campaign page doesn't follow** files that are being uploaded or read until its tab is looked at again, and calls a half-sent file "on its way".
- **Someone else's page doesn't follow an upload** either. It says that not all of the file is here yet.
- **A JTL with a header and no requests** counts as read, with 0 requests and no warning.
- **A server that dies, or a browser that hangs up, between starting an upload in S3 and saving its row** leaves an empty upload in S3 that the cleanup can't see. A rule in the storage itself can delete those.
- **Two names can still look the same**, with "é" typed in two ways or a zero-width character in the middle. Catching that needs a Unicode library.
- **An address with broken text instead of an ID**, such as `/api/workspaces/%FF`, gets a plain 400 in English and not our 404. Older routes do it too. It reveals nothing.
- **A role can't be taken away.** There is no command for it, only for changing it. This matters more once clients have a role on a project.
- **The calculation method** is "a setting on the campaign, built now" in `pipeline.md`, but no task has it. It fits where numbers are first computed: the interface in task 5, the setting in task 10.
- **Phase 1 ends with a real pair**, while `quality.md` allows real data only in tasks 5 and 13, and in 3 once its pull request is merged. Pull request 8 leaves that step to Ahmed.
- **Old and new version side by side** during an update is a rule in `architecture.md`, but no check covers it. The migration check only covers the schema.
