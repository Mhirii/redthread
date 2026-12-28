# 3. JTL and JMX parsing: user actions, nesting, label matching

Status: done

## Goal

Read a JTL and its JMX, however messy, and say which script element each result row belongs to. Whatever can't be read or matched is counted and listed.

## Decisions for Ahmed

All three approved as recommended on 2026-12-27.

1. **Run our parser on the real files in `local-data/`, printing only counts.** `quality.md` allows real data only in tasks 5 and 13. Recommended: yes, with the [wording and limits below](#real-files).
2. **Read XML JTLs too.** `pipeline.md` says CSV or XML, `product.md` says CSV only. Recommended: both, and fix `product.md`.
3. **Move Parquet and aggregates to task 5.** Detection is the first to read them, and DataFusion decides which Parquet version fits. Recommended: yes. Until then, the parser hands over rows one by one and stores nothing.

## In scope

| Area | What | Where |
|---|---|---|
| Check against JMeter | Run the JMX from `testgen` in a real JMeter, compare, and fix `testgen` where it differs | `crates/testgen` |
| JTL reader | CSV and XML, read as a stream. Finds the format by itself, skips and counts broken lines, drops response bodies. | `crates/ingest` |
| JMX reader | The full element tree with its properties, credentials already removed | `crates/ingest` |
| Hostile files | Refuses DOCTYPE, too much depth, and files too big once unpacked | `crates/ingest` |
| Script structure | Thread groups, user actions, controllers and requests. Skips disabled elements, follows Module Controllers, Include Controllers and test fragments. | `crates/script` |
| Load model and assertions | [What is read](#load-model-and-assertions) | `crates/script` |
| Label matching | Names with variables become patterns. Each row gets an element, marked matched or guessed, or is listed as unmatched. | `crates/script` |
| Types | `ElementId`, `ElementKind` and `ScriptElement` from `domain.md`, plus the load model and assertions | `crates/core` |
| Test data | Messy and hostile files, a script with modules, includes and fragments, XML JTLs, and a JTL of any size | `crates/testgen` |
| Benchmark | Parsing time on `main` and on the branch in `just merge-check`, warning only. The 2 GB parse in the tag workflow. | `scripts/`, `.github/workflows/tag.yml` |
| Real files, if decision 1 is yes | The counting tool, and stricter deny rules | `crates/script/examples/`, `.claude/settings.json` |
| Docs | The [fixes below](#docs-to-fix) | `docs/`, `crates/ingest/CLAUDE.md` |

New dependencies also touch `Cargo.toml` and `Cargo.lock`.

### How reading a JTL works

- **Format:** compression, encoding, CSV or XML, delimiter, header and timestamp format are found from the start of the file. Without a header, columns come from their content and JMeter's default order.
- **Required:** time, elapsed, label and success. If one can't be worked out, stop.
- **Optional columns:** a missing one is reported with what it turns off and the JMeter setting that brings it back.
- **Broken lines:** skipped and counted, with the first line numbers. Above 1% the result is an error, unless the caller asks to continue. One unclosed quote must not swallow the rest of the file.
- **Import settings:** timezone, whether `timeStamp` is the start or the end of a sample, and continuing despite broken lines. They are arguments now, and fields on the upload page in task 6.
- **Time without a timezone:** read as the timezone given. If none is given, UTC, marked as guessed.
- **Row kind:** each row is a request or a transaction controller, so nobody counts both together later.
- **Errors** give the problem, the line and the fix. They never quote the file, because errors end up in logs.

### How matching works

1. The thread name gives the thread group, including JMeter's prefix for remote injectors.
2. Only enabled elements of that group and of the same row kind are considered.
3. An exact name wins over a pattern. If one element fits, it is **matched**.
4. If several fit, or the name is only a variable, the row's place among its neighbours in the same thread decides, and it is marked **guessed**.
5. If nothing fits, the label is listed as **unmatched**, with its row count and the reason.

With "Generate parent sample", a CSV JTL holds the controller's row first, then a row for each request in it. An XML JTL has them nested. With `jmeter.save.saveservice.subresults=false` they are missing from both, so they are marked as hidden and not as missing. Other nested results, such as redirects, are counted but aren't rows of their own.

### Load model and assertions

- **Thread groups:** threads, ramp-up, duration, delay, loops, and the action after a sampler error, for the normal, setUp and tearDown kinds.
- **Values written as variables** are resolved when the JMX itself has the value, such as a user defined variable or the default of `${__P(threads,10)}`. Otherwise they stay unknown and are shown as such.
- **Plugin thread groups** work for matching. Their load shape is marked unknown; see [Out of scope](#out-of-scope).
- **Assertions:** kind, what they check, and which requests they apply to.

### Credentials

They are removed before the tree leaves `ingest`, so no later code can store, log or show them.

- **Covered:** passwords in the Authorization Manager and JDBC settings, authorization, cookie and API key headers, and any property, parameter, variable, body field, URL or script assignment whose name looks like a password, token, secret or key.
- **Kept:** references such as `${token}`, because task 4 needs them for dependencies.
- **Limit:** a secret written in free text under an innocent name can't be recognised.

### Real files

- `cargo run --example count -- <folder>` runs our parser on every JTL and JMX in the folder and its subfolders, on this machine only. It is a development tool and isn't in the product.
- It prints rows read, skipped, matched, guessed and unmatched, the reasons, and known JMeter element types with the rest as "other".
- It never prints a label, URL, host, thread name, variable, file name or folder name. Files are "JTL 1", "JMX 2". A test checks this.
- **ZIP files:** one holding exactly one file, a JTL or a JMX, is read like the others. The rest are skipped, and the tool prints how many.
- Each JTL is tried with each JMX, and the pair with the fewest unmatched rows shows which belong together.
- The counts are a report for Ahmed, not a pass mark. Problems they show are reproduced in `testgen`, never copied.
- The deny rules cover `local-data/` in any checkout, and also ZIP and JSON files. Today they look tied to the current checkout, while the files are in the main one. This was not tested, since that means opening a file.

Exact changes to `quality.md`:

| Now | Becomes |
|---|---|
| "Real data is used only in tasks 5 and 13, locally, from `local-data/`, which git ignores." | "Real data is used only in tasks 3, 5 and 13, locally, from `local-data/`, which git ignores. In task 3, only our own parser reads it, and it prints only counts: no label, URL, host or file name." |
| "It may run `redthread analyze` on them and read the output" | "It may run the counting tool from task 3 and `redthread analyze` on them and read the output" |

The other files help later: the delivered report in tasks 5 and 12, Dynatrace and Grafana exports in 15 and 19, screenshots in 16, OctoPerf data in 18.

## Out of scope

| Requirement | Done in |
|---|---|
| Variables, extractors, dependencies, the self-check, iterations, script gaps | Task 4 |
| Parquet, aggregates, and the DataFusion memory limits | Task 5 |
| Load shape of plugin thread groups | Task 5, the first to use it, if the real scripts have them |
| `anonymize`, `analyze`, phases, SLAs, detection | Task 5 |
| Upload, its size limit, fields for the import settings, included JMX files, the parse results page | Task 6 |
| Keeping the originals and Parquet in S3, the parsing job off the async threads, its span and metrics | Task 6 |
| JMeter logs, metrics CSV, screenshots, and their hostile files | Tasks 14, 15 and 16 |
| Working out OctoPerf's method | Task 18 |

### Every line of the docs

Each line of [Structure](../script-model.md#structure) and of these parts of [pipeline.md](../pipeline.md), in order.

| Line | Where |
|---|---|
| **Structure** | |
| The JMX has the tree | 3 |
| Map labels to thread groups, user actions and requests | 3 |
| Labels with variables become patterns | 3 |
| Transaction controllers with and without a parent sample | 3 |
| Ambiguous matches get a guess, marked | 3 |
| Unmatched labels are listed | 3, shown on the page in 6 |
| Disabled elements, Module and Include Controllers, fragments | 3 |
| **Ingest** | |
| Stream the JTL | 3 |
| Samples to Parquet | 5, stored in S3 in 6 |
| Keep the originals | 6, the first to store a file |
| Drop response bodies | 3 |
| Load model, assertions, script model | 3, with dependencies in 4 |
| Remove credentials from the JMX, and keep them out of logs | 3 |
| **Messy files** | |
| Detect the format | 3 |
| No header | 3 |
| Skip and count broken lines | 3, shown in 6 |
| Missing optional columns | 3, shown in 6 |
| Required columns | 3 |
| Stop above 1% broken lines | 3, with the button to continue in 6 |
| Errors that help | 3 |
| **Hostile files** | |
| XML: nothing external, limits on depth and expansion | 3 |
| Limits on file size, and after decompression | After decompression in 3, on upload in 6 |
| In code, no AI scan | Nothing to build |
| Markdown without raw HTML, allowed links only | 8, the first to show Markdown. The content security policy came with 2. |
| Uploads served as downloads, images re-encoded | 6 for downloads, 16 for images |
| One hostile file per case in `testgen` | 3 for JTL, JMX and compressed files. The others come with their parser. |
| **Aggregates** | |
| Counts, errors, throughput, threads and times per bucket | 5 |

From [the traps](../pipeline.md#traps-that-compile-and-still-give-wrong-results), task 3 handles units, timezones, `timeStamp` as start or end, controller rows, and labels with variables.

### Not in the docs

- **The counting tool** and the stricter deny rules (decision 1).
- **A small JTL written by JMeter itself** from our synthetic script, kept in `crates/testgen/`. The same AI writes `testgen` and the parser, so both could share a mistake. This file can't. JMeter can write a hostname, so before it is committed it is checked for this machine's name, the user name and local paths.
- **ZIP as well as gzip.** The docs only say "compressed". A ZIP must hold exactly one file.
- **A last line cut off by a crash** is counted, but not towards the 1%. Otherwise a short file would be refused for it.
- **The list of unmatched labels** stops at 1,000 different ones, followed by how many rows the rest cover. Without a limit, memory could grow with the file.

## Acceptance criteria

- [x] JMeter 5.6.3 loads and runs the JMX of both existing scenarios without a script error, and every difference from its JTL is fixed or explained.
- [x] In both scenarios, every row gets the element that `testgen` says it came from. Only rows with an ambiguous name are marked as guessed.
- [x] The fifty `Get product ...` labels end up under one element.
- [x] Both transaction controller modes give the right nesting, from CSV and from XML.
- [x] Requests reached through a Module Controller, an Include Controller or a fragment are matched. Disabled ones never are. A missing included file is reported by element.
- [x] Rows read plus rows skipped always equal the rows in the file, and matched, guessed and unmatched always add up to the rows read.
- [x] The same results written in each supported format give the same rows: CSV or XML, each delimiter, with or without header, each timestamp format and encoding, plain, gzip or ZIP.
- [x] A file cut off in its last line is read, with one skipped line. One with more than 1% broken lines is refused, and read when asked to continue.
- [x] Each missing required column stops with an error naming it. Each missing optional one is reported with its JMeter setting.
- [x] Every hostile file is refused with its own error, and none causes a crash, a network call or a file read.
- [x] No planted secret is in the JMX tree or in any error, and `${...}` references are still there.
- [x] The load model and assertions of the synthetic scripts match values written by hand.
- [x] Peak memory for a 2 GB JTL is at most 20% above that for a 200 MB one.
- [x] `just merge-check` posts the parsing time of `main` and of the branch, and the tag workflow has the 2 GB step.
- [x] Only if decision 1 is yes: every real JTL is read or refused with a reason, Ahmed has the counts, and the output holds nothing but counts.
- [x] Nothing in the repo comes from `local-data/`.

## Tests

| Test | What it proves |
|---|---|
| Truth from `testgen` | Each row's element is known when it is generated, so matching is checked row by row |
| JTL written by JMeter | The parser reads what JMeter really writes |
| Same rows in every format | Detection never changes the data |
| Matching cases | Same name twice, name that is only a variable, two patterns that fit, functions in names, controller and request with the same name, remote injectors |
| Module, include and fragment | Nesting is followed, and a script that includes itself stops with an error |
| Broken lines | Cut-off line, unclosed quote, wrong number of columns, bad number, just under and just over 1% |
| Hostile files | DOCTYPE, expanding entities, external file and address, great depth, huge value, zip bomb, ZIP with several files |
| Planted secrets | One in each covered place, searched for in the tree and in every error |
| Property tests | Any bytes give a result or an error, never a crash. Written rows read back the same. |
| Counting tool | Run on marked synthetic files, it prints none of the marks |

Expected values are written by hand, not copied from the parser's output.

## Checks

The fast set, the PR set and `just merge-check` from [quality.md](../quality.md#quality-gates), limited to what exists after this task. The benchmark joins the heavy set. The 2 GB step only measures until the first tag, which gives the limit, as `quality.md` says.

## Steps

Two pull requests.

| # | Step |
|---|---|
| | **A: reading files** |
| 1 | Run the `testgen` JMX in JMeter, in copies outside the repo that last 2 minutes and call a small local server. Write CSV and XML JTLs, compare, fix `testgen`. **Stop if the reviewed scenarios or their expected results would change.** |
| 2 | Messy and hostile files in `testgen` |
| 3 | JTL reader: CSV, then XML, then compression |
| 4 | JMX reader, limits, credentials |
| 5 | Benchmark, docs, review by a fresh session, pull request |
| | **B: matching** |
| 6 | Script structure, with modules, includes and fragments |
| 7 | Load model and assertions |
| 8 | Label matching |
| 9 | Counting tool, then the real files. **Stop to give Ahmed the counts.** |
| 10 | Docs, evidence, review by a fresh session, pull request |

## Risks and assumptions

**This machine, checked on 2026-12-27**

- JMeter 5.6.3 is installed and starts. Nothing to install.
- `local-data/` holds 21 JTL files (1.1 GB, the largest 216 MB), 3 JMX and 17 ZIP files. They were counted by extension and size; none was opened.

**New dependencies**

Versions and licences read from crates.io on 2026-12-27. `cargo deny` accepts them with everything they bring in. Approving this plan approves them.

| For | Package | Licence |
|---|---|---|
| gzip | flate2 1.2 | MIT or Apache-2.0 |
| ZIP, deflate only | zip 9.10 | MIT |
| Encodings | encoding_rs 0.8 | (Apache-2.0 or MIT) and BSD-3-Clause |
| Property tests, not shipped | proptest 1.12 | MIT or Apache-2.0 |

`csv` and `quick-xml` are already in the repo. `quick-xml` doesn't expand custom entities by itself, but its streaming reader has no depth limit, so the limits are our own code.

**Choices made**

- **Limits, to be set in config from task 6:** 20 GB unpacked for a JTL, 50 MB for a JMX, 100 levels deep, 10 MB for one value.
- **DOCTYPE is always refused.** JMeter doesn't write one.
- **Included files** are only taken from the files given with the JMX. A path written in a JMX is never opened.
- **Element IDs** come from the content of the JMX and the element's place in it, so parsing twice gives the same IDs. An element reached through two modules has two places, so two IDs.
- **ZIP needs a file it can jump around in**, so task 6 has to put it on local disk first.
- **Day and month in either order** (03/04): use the order that fits all the first lines. If both do, stop and ask for the format.

**Main risks**

- **Ambiguous names.** Guessing from neighbours can be wrong when samples are missing. That is why a guess stays marked, and later tasks can see it.
- **Names set by scripts.** A script can rename a sample while the test runs. Those rows are unmatched and listed.
- **Real files that match badly.** Counts alone may not say why, and `anonymize` only comes in task 5. Ahmed would then have to look at the file himself, or the fix waits for task 5.

### Docs to fix

| Where | Fix |
|---|---|
| `product.md` | "JTL (CSV)" becomes "JTL (CSV or XML)", with decision 2 |
| `quality.md` | The two sentences under [Real files](#real-files), with decision 1 |
| `tasks.md` | Status, and what moved: Parquet and aggregates to 5; upload limits, import settings, included files, originals and job to 6 |
| `pipeline.md` | The choices above: compression, limits, the cut-off last line, time without a timezone |
| `script-model.md` | How a guess is made, and the limit on the unmatched list |
| `domain.md` | The load model and assertion types |
| `crates/ingest/CLAUDE.md` | "Test with files from `testgen` only" also allows the JTL written by JMeter from our synthetic script and, with decision 1, the counting tool on the real files |
| `decisions.md` | Decision 3, and credentials removed inside the parser |

## Evidence

**A: reading files**

| Criterion | Shown by |
|---|---|
| JMeter runs both scenarios | JMeter 5.6.3 ran each JMX in a shortened copy without a script error. Its CSV and XML were compared with ours, and no difference that changes a reading is left. Done by hand once, and the output isn't kept. |
| Read plus skipped equals the file | `broken_rows_and_blank_lines`, `damaged_lines_are_counted_and_the_rest_is_read`, `samples_inside_something_unknown_are_counted`, and the property tests in `jtl.rs` |
| Same rows in every format | `formats.rs` with one test per layout, `written_times_are_the_same_moments`, `jmeter_files` |
| Cut off, and the 1% limit | `cut_off`, `cut_inside_a_long_message`, `one_percent` |
| Missing columns | `missing_columns`, `every_missing_column_says_what_to_do`, `a_missing_csv_column`, `a_missing_xml_attribute` |
| Hostile files | `every_hostile_file_is_refused_for_its_own_reason`, `no_text_takes_forever`, `a_very_long_class_with_many_properties_is_quick`. The parser has no code that opens a file or an address. |
| Planted secrets | `no_planted_credential_survives` with 36 places and 9 references, `errors_never_quote_the_file` |
| Memory | 2.5 MB at the peak for 200 MB and for 2 GB, measured with `/usr/bin/time -l target/release/examples/parse <file>` |
| Speed | 200 MB of CSV in about 0.5 s, 2 GB in 4.7 s. `just merge-check` shows both branches, and the tag workflow parses 2 GB. |
| Nothing from `local-data/` | Every sample comes from `testgen`. The JMeter files were searched for this machine's name, the user name and local paths. |

**B: matching**

| Criterion | Shown by |
|---|---|
| Every row gets its element, and only ambiguous names are guesses | `every_row_of_the_clean_run`, `every_row_of_the_login_cascade` and the same two in XML, against the element that `testgen` keeps for each row. `what_jmeter_ran_goes_to_its_elements` compares the number of rows of each element, for the results JMeter wrote. |
| Fifty product labels, one element | The same four |
| Both kinds of transaction | The same, and `a_shared_name_goes_to_the_transaction_around_it`, `a_normal_transaction_in_a_parent_sample`, `transactions_with_the_same_name` |
| Modules, includes, fragments, switched-off elements | `what_jmeter_ran_goes_to_its_elements` for the rows. For the structure: `modules_run_what_is_switched_off`, `includes`, `a_module_takes_the_last_element_with_its_path`, `a_script_that_runs_itself_is_refused` |
| Matched, guessed and unmatched add up | `run` in `tests/common/mod.rs` checks it for nearly every matching test |
| Load and assertions | `the_load_of_the_sample`, `the_checks_of_the_sample`, `the_generated_script`, `checks_written_in_other_ways`, `variables_come_from_everything_that_jmeter_reads` |
| Time and memory have limits | `a_script_that_multiplies_is_refused`, `what_modules_repeat_has_a_limit_too`, `matching_is_given_up_when_it_never_ends`, `slow_rows_cost_more_than_they_are_allowed`, `comparing_transactions_costs_more_than_is_allowed`, `labels_without_a_thread_are_forgotten_too`, `sets_of_groups_are_counted_and_forgotten` |
| The counting tool prints nothing from the files | `it_prints_nothing_from_the_files` |
| Real files | Checked: all of them were read. The counts were reported outside the repo. |
| Speed and memory | Matching adds about 0.1 s to 200 MB of CSV, in about 4 MB of memory |

## Differences from the first version

- **Parent samples in a CSV.** The plan said the file holds only the controller's row. Running JMeter showed otherwise, so [How matching works](#how-matching-works), `testgen` and the expected result of the login cascade changed. Approved by Ahmed.
- **A limit of 2 million elements in a JMX.** Without it, a 50 MB file could use far more memory than its size.
- **Results of two runs in one XML file**, which JMeter writes when it was killed and started again, are read as one.
- **At most 100,000 samples nested in one**, so that memory stays bounded.
- **Averaged results are refused.** In JMeter's statistical mode a row stands for several requests. Without a header this can't be seen.
- **Dates with two digits everywhere** (26/03/27) ask for the order, unless the second number can only be a day.
- **Redirects and embedded resources in a CSV** are recognised by their name, order and time, and counted as nested.
- **A third kind of row.** A row that shows neither a request nor a transaction, for want of a message, a type and an address, is marked unknown instead of guessed.
- **macOS's hidden `__MACOSX` entries** don't count as files in a ZIP.
- **Names of requests keep their words.** Only a credential in an address or after `Bearer` goes, because the results repeat the name and it has to match.
- **What extractors look for stays**, such as `"access_token":"(.+?)"`, because task 4 needs it.
- **Nested results can end after their request.** JMeter corrects the clock for each result on its own, so the end can be a few milliseconds off. The first rule wanted it inside, and lost the rows after it too. Seen on the real files, and explained by JMeter's `SampleResult`.
- **An exact name doesn't always win.** When another element's variables can give it too, it is a guess, because either may have written the row.
- **A name that is only a variable** counts only when nothing else fits. It fits every label, so it would make every row a guess.
- **Matching gives up** on a script made to be slow. The rows left are listed as unmatched, with that reason.
- **The counting tool also prints** the file formats, the load, the parts of a script that couldn't be followed, and what unknown names look like. These are counts and fixed words too.

## Decided for Ahmed

- **Matching may take half a minute more than usual before it gives up.** A real script with hundreds of names that have a variable early, and a new label on every row, then still gets through.
- **`memchr` is a direct dependency of `crates/script`**, to compare names faster. It was already in the build, and its licence (MIT) is on the list.
- **When matching gives up, no row after that gets an element**, also not one whose label was matched before. Half a result that looks complete would be worse.

## Noticed, not done

- A script made to be slow can still take minutes, and one with half a million thread groups takes about 0.8 GB. No more work goes into that ([decisions.md](../decisions.md)).
- Labels and addresses in the results can hold a token, as in `/x?token=abc`. The parser passes them on as they are, because nothing stores them yet. Whoever stores the rows first (task 5 or 6) has to clean them.
- In XML, when the start tag of a request is damaged beyond reading, the redirects inside it are read as requests. One broken sample is counted.
- The parser counts broken lines without saying what is wrong with each.
- A nested result shorter than the change of JMeter's clock can seem to start after its request ended. It is then read as a request, and so are the ones after it.
- "Ignore status" on a response assertion isn't kept. It turns an error into a success, so it may matter for error rates.
- Two included files with the same name in different folders can't be told apart. The first one is used.
- The deny rules for `local-data/` didn't stop a made-up file in a folder of that name from being opened in the session that built this. The rule itself was followed: nothing there was opened.
