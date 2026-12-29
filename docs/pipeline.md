# Pipeline

From uploaded files to incidents: ingest, SLAs, phases, detection, reconcile.

**Ingest**

- Stream the JTL; never load it whole into memory.
- Write samples to Parquet, one dataset per run.
- Keep the original files in storage.
- Drop response bodies.
- Extract the load model, assertions and script model ([script-model.md](script-model.md)) from the JMX.
- Scrub credentials and tokens from the JMX before any agent can read it. Keep them out of logs too. The parser does it before it returns anything, wherever a name looks like a password, token, secret or key. References such as `${token}` stay, because the script model needs them. A secret in free text under an innocent name can't be recognised, and neither can one in an SQL command such as `CREATE USER ann IDENTIFIED BY '...'`.

**Messy files**

Try hard first, then fail clearly.

- Detect the format: CSV or XML, delimiter, header or none, timestamp format, encoding, compressed or not. The encoding is UTF-8, UTF-16 or the one an XML file declares, and a CSV line that is none of them is read as Windows-1252. Compressed means gzip, or a ZIP holding exactly one file.
- Without a header, work out the columns from their content and JMeter's default order.
- Skip broken lines, such as a last line cut off by a crash. Count them and show the count.
- `IdleTime`, `Latency` and `Connect` below zero count as 0, and the line is kept: JMeter works them out from two clocks. The start and the duration have to be right.
- A quote that never closes costs its own line, not the rest of the file. At the very end of a file it may be a message cut off by a crash, so the lines after it go with it.
- Redirects and embedded resources, which JMeter writes next to their request, are counted but aren't rows of their own. A row is one when it has the request's name and the next number, and starts before the request ends. It can end a little later, because JMeter corrects the clock for each result. Ones named by their address must also end inside it.
- A time without a timezone is read in the one the user gives. Without one it is read as UTC, and marked as guessed.
- Dates like 03/04 use the order that fits the first lines. If both fit, stop and ask.
- If optional columns are missing, turn off only what needs them, and say what was turned off and which JMeter setting brings it back.
- Time, elapsed, label and success are required. If one can't be worked out, stop.
- Stop too if more than 1% of lines are broken, because the results would mislead. The user can choose to continue. A last line cut off by a crash doesn't count towards the 1%.
- Stop if a row stands for several requests, as with JMeter's statistical mode: percentiles would be wrong.
- An error says what is wrong, on which line, and how to fix it. "Parsing failed" is not an error message.

**Uploads**

- JTL, JMX, logs of JMeter (`.log`), and metrics as `.csv`, each plain, as `.gz`, or as `.zip` with one file. The name decides at the start: the server takes `results.jtl.zip`, but not `results.zip`.
- **A ZIP with several files** is taken apart in the browser, as if they had been chosen one by one, also from folders in it. Nothing is unpacked there: each file goes up as `.gz` with the bytes that the ZIP holds, so its size doesn't matter. JMeter results named `.csv` are sent as `.jtl`. Other files in it are named as left out, also a ZIP in the ZIP, and one with a password is refused.
- **Metrics:** the first column whose values are times is the time, and each column of numbers is a curve. The browser sends its timezone, which counts when the times have none, and the run page offers UTC instead. JMeter results named `.csv` are refused with the advice to name them `.jtl`. Metrics never start the matching or the analysis of the run again, and neither waits for them. They are read from the file each time, down to 500 values for each curve, with the highest of each stretch kept.
- **Files exported from Grafana and Dynatrace** are read as they are. A first line such as `sep=,` names the separator. Values with a unit are turned into one unit for each curve, which stands behind its name: times into ms, sizes into MiB, `mCores` into `Cores`, and any other unit stays. The first value with a unit decides, and a later one with another unit, or with none, is left out, except 0. When each value has a row of its own and columns of text say whose it is, each combination of texts becomes a curve named after them, up to 50.
- **Metrics that moved:** the box names up to three metrics that left their usual range when the first problem began, and draws them first. The page draws 8 curves: the other places go to the files in turn, one curve each. The rest are in a closed list by file, where a press draws a curve and another takes it away. Nothing of that is stored. The range is that of up to 15 minutes with as many users, until 2 minutes before. It names no cause, because with many metrics some move by chance.
- **Pictures:** a person adds a PNG, JPEG or WebP to a card, with 10 MB at most. It belongs to the run of the card, or to the newest one when the card has none. It counts as read at once: no job starts, the results of the run stay as they are, and the run doesn't list it.
- A JTL can have 5 GB (`UPLOAD_LIMIT_GB`), a JMX or a CSV 50 MB, a log 1 GB. Both the announced size and what arrives are checked.
- An upload without a new part for 7 days (`UPLOAD_RETENTION_DAYS`) is deleted by the hourly cleanup.

**Reading a file**

- One job per file starts when its upload is complete. The file goes through these states: uploading, waiting, reading, then read, refused or failed.
- **Refused** means the file is the problem. The answer has a code with the line, the column or the limit, never the content. **Failed** means we are the problem, such as S3 being down. A file is tried again after 10 seconds, then 1, 5 and 30 minutes. After 5 starts we stop, and saving its settings tries again.
- **Settings per file:** timezone, order of day and month, whether `timeStamp` is the start or the end, and continuing despite more than 1% broken lines. They come with the upload or later. Changing one reads the file again, and a late result with the old ones is dropped.
- **Left out:** the file stays stored and counts for nothing.
- **The same file twice in one run** is refused, because every request would count twice.
- The first time is the earliest start, the last time is when the last request ended, with its pauses.

**Script results of a run**

- One job per run puts its script and its results together, again whenever one of its files is read, left out or chosen as the main script, and after a person corrects a match. It waits while a file is still being read, so the order of the uploads never matters, and reads the results a second time.
- **The main script** is the one that no other script of the run includes. If several are left, a person chooses in the settings of a file.
- **Included files** come only from the run, by name without the folder. The newest counts when two have the same name. A missing one is listed by name, with the element that asks for it.
- **Several results** are added up. Labels lose their tokens first, so `/x?token=a` and `/x?token=b` become one.
- The answer is one file in S3. The one before stays available until the next is ready.

**Analysis of a run**

- One job per run, after its files are read and its script is matched, and again whenever one of these changes. It stores the rows as Parquet, then phases, figures, and users and p90 for every 10 s of the main action: the one that breaks its limit most, or else the user action with the most samples.
- The result also says how each element is called, and how many failures of each go back to a request outside it or to an outage.
- With confirmed SLAs, the result also has the verdict, the incidents with their consequences, and the comparison with the baseline. Without them, it stops after the figures.
- What starts it again, in the same transaction as the change:

  | What changed | Which runs | Rows again |
  |---|---|---|
  | Files, their settings, the main script, a label or dependency that a person corrected | This one | Yes |
  | The SLAs | All of the campaign that have results | No, unless they are just being written |
  | Another run is the baseline, or none | All of the campaign that have results | No |
  | An edge between two phases, moved by a person or put back | This one | No |
  | The time that confirmed cards leave out, also by an undo | The one the time is in | No |
  | New figures, moved phases, other time left out or another script of the baseline, once its own analysis is done | All others of the campaign that have results | No |
  | Our calculation, after an update. An hourly job looks for results of an older version, and for runs with results that were read and never analyzed. It leaves alone what failed. | Those | Yes |

- New SLAs analyze each run once. The baseline then gives the same figures as before, so it asks for no other run.
- New SLAs, another baseline, moved phases and time that is left out only need the stored rows, and the cascades stored next to them. If these are gone or were written by an older calculation, the results are read again.
- Without a script, or with one that can't be used, rows are grouped by label, and the result says so. SLAs name what is in the script, so without one they aren't checked. With two possible main scripts, it waits for the choice.
- A late result is dropped, and rows and results that nothing needs are deleted. Tries and waits are those of a file.

**Hostile files**

Anything uploaded or typed may be an attack.

- The XML parser never loads external files or addresses, and has limits on depth and expansion.
- Limits on file size, and on size after decompression.
- A DOCTYPE is always refused, since JMeter never writes one.
- Limits: 20 GB unpacked for a JTL and 50 MB for a JMX, 100 levels deep, 10 MB for one value or for one sample with everything inside it, 2 million elements in a JMX, 100,000 samples nested in one.
- This is done in code, not by an AI scan. A scan would cost money, send potentially sensitive files to a model and still miss things.
- Markdown never renders raw HTML, and links allow only http, https and mail. A strict content security policy blocks any script that slips through.
- Uploaded files are served as downloads, never as pages. Images are re-encoded.
- `testgen` includes one hostile file per case, and the tests expect a refusal.

**JMeter logs**

`jmeter.log` and every `jmeter-server.log` answer a question nothing else can: was the application slow, or was the load generator struggling?

**Now:** a log is a file of the run. The run page shows what went wrong in it, and matching and analysis neither wait for it nor start again.

- Warnings and errors that only differ in their numbers are one, with how often they came and the first and last time. "…" stands for each word that wasn't the same in all of them. The same goes for the word after "for", "user", "username" or "account", when at least three messages differ only in it, and an address such as `anna@bank.example` is always "…". The 20 most frequent are kept, and the others are counted.
- Three problems are recognised, also in a stack trace: out of memory, no free network ports or open files, and a remote load generator that was lost.
- The times have no timezone. The browser sends its own with the file, and "Guessed for you" offers UTC. An agent that sends none gets UTC, with a note.
- Credentials go the same way as in a JMX, before anything is kept.

**Later:**

- Tag each message with its injector.
- Look for more injector problems: long garbage collection pauses, threads that never started.
- They become symptoms such as "Injector 3 ran out of heap at 14:31". They are internal by default, like everything else.
- When one overlaps an application symptom, propose a `contradicts` link and mark the results of that time window as unreliable.
- Guess the timezone by lining them up with the JTL, as in [script-model.md](script-model.md#asking-the-user).

**Aggregates**

Per run, transaction and time bucket (10 s by default): count, errors, throughput, active threads, and how many samples took each number of milliseconds. JMeter records whole milliseconds, so these counts stay small, can be added together for any period, and give exact percentiles.

**Users.** JMeter writes how many threads its own machine has, so the numbers of all load generators in a file are added up. Some tools write the total of all into each row of a merged file. Then the largest number in each 10 s counts, for the whole test and for each thread group.

- A thread is there from its first row to its last. At the time with the most threads, among those with two load generators or more, a file holds totals when **every** load generator says 90% to 110% of the threads that the names show. Of JMeter's own numbers, two can't both be 90% of all.
- The result keeps the load next to the plan: load generators, whether totals were counted once, the most users in any 10 s, and the planned ones. Those are the most that the main thread groups have at once by their own schedule, times the load generators, also when the run was stopped early. The result says when a property sets them, and has none when loops end a group, or when groups or files run one after the other.
- It also holds the part of their time in which users had no request running. When a file only has user actions, nobody knows.

**Numbers per scenario.** The result holds them for the whole run, and for each main thread group of the script with its name, its number of user actions and its share of the planned users. Without a script there is only the whole run, by label.

- For every 10 s: users, average, samples and errors.
- For each user action, each request and all together: samples, errors, average, p90, p95, p99 and the limits it broke in the whole run.
- "All together" is the user actions that are in no other one, or their times would count twice. Without user actions, it is the requests. The points count the same samples, so the chart and the table agree.
- There is no share when a property on the command line may have changed the users or times of a main thread group.

**Calculation methods**

Tools disagree on percentiles, and people will compare. The method is a setting on the campaign:

| Method | How | When |
|---|---|---|
| Default | Exact, over every sample | v0 |
| JMeter | Like the HTML dashboard, including its window of the last 20,000 samples | Later |
| OctoPerf | As close as we can get to OctoPerf's report | Later |

- It applies to the numbers shown, the SLA verdict and the report. **Detection always uses Default**, so changing the method never makes a problem appear or vanish.
- One method for a whole campaign, or its runs can't be compared.
- The report states the method, and the version of our calculation.
- Changing it is recorded in the history. If the change turns a failed SLA into a pass, or the reverse, the editor is told which ones.
- With the JMeter method on a run of more than 20,000 samples, warn the editor when the window hides a real difference.
- Once a second method exists, clicking a number shows it in every method, side by side, with the reason for the gap.
- Build the setting and a small interface for methods now, with only Default behind it. A method that isn't ready is not offered.

**Working out OctoPerf's method.** This is done once, during development. Users never have to export anything from OctoPerf.

- Compare a few OctoPerf reports with the raw JTLs of the same tests, one difference at a time: units, failed samples, containers against requests, time range, then percentiles.
- OctoPerf stores results in Elasticsearch, whose percentiles are estimates. So expect to match closely, not to the millisecond.
- Accept it when every average, error rate and percentile is within 1% on tests that weren't used to work it out. Until then it isn't offered. Label it "OctoPerf-like".
- Recheck it when OctoPerf changes version.

**SLA rules, kept simple**

- A default for all transactions, plus overrides per transaction.
- A **transaction** is a user action that is in no other one, or a request outside any. An override may also name one inside, by the name it has in the script. Then only the limits of the override count for it.
- An override changes only the limits it names. The others stay those of the default.
- A limit may be reached, not passed. With fewer than 20 samples, the answer is "too few to say".
- The verdict is for the whole run, with each phase next to it.
- Metrics: average, p90 and error rate by default; p95 and other percentiles optional.
- **Required for a verdict.** There are no built-in values. Files are parsed and phases and figures are shown right away, but SLA checks and detection wait until SLAs are set.
- Ask once, not at every upload: SLAs are set on the campaign and apply to all its runs. One limit is enough, and what has none isn't checked.
- A new campaign starts with a copy from the project's newest campaign with confirmed SLAs, and shows its name. **Until a person saves the copy, it counts as not set**, and no other campaign copies it.
- Through MCP, `set_sla` does the same, and a run without SLAs returns a clear error saying so.
- Set in the UI. A YAML file can fill in the form, and nothing is saved until a person does. A wrong file changes nothing, and the answer names the line:

```yaml
default:
  avg_ms: 1000
  p90_ms: 2000
  error_rate: 0.01
overrides:
  "Checkout":
    p90_ms: 3000
    p95_ms: 4000
```

The numbers above are only examples.

**Phases of a run**

Nothing is excluded, except time that a person leaves out. Some problems only show during ramp-up: cold caches, slow autoscaling, connection storms.

- A **level** is 60 s or more in which the users change by at most 1% of the peak. It goes on while no more than 5% of its users are lost, because threads die. Three or more in a row that each rise by less than 5% of the peak are a slow climb, and only the last counts. After the level with the most users, a level with fewer only counts when it lasts at least a tenth as long. Otherwise it is part of the ramp-down, because users often leave one after the other.
- The phases of a run are the ramp-up before the first level, each level, each climb between two, and the ramp-down after the last. If the users still rise after it, that is a climb too. One level is called steady load, several are steps. Without a level, the time from the first to the last 95% of the peak counts as one.
- The load of the main thread groups in the JMX gives them, checked against the active threads in the JTL. If the threads are more than 30 s off plan, they win and the output says so. Without a usable plan, they decide alone. That is so when a property sets the load, when loops end the test, or when the groups run one after the other. Without either, the run is one phase.
- Phases start and end on whole buckets of 10 s. A ramp-up or ramp-down of a single one joins the level next to it. They don't leave gaps.
- **A person can move the edges between them,** in steps of 10 s. Every phase keeps 10 s or more, and their kinds, their number and the ends of the run stay. Users, figures, verdicts, detection and the comparison then go by the moved edges. The result also keeps the guess, for the way back.
- Moved edges belong to the files that count, with their settings and the main script. When these change, the guess counts again and the result says so. When they are the same again, the edges count again. They are also set aside when a corrected label or dependency gives other kinds of phases.
- Edges are only taken for the guess of the last result, and not while a newer guess is on its way.
- **Time left out of the numbers** comes from confirmed cards that aren't private ([domain.md](domain.md)). Figures, verdicts and what differs from the baseline go without each bucket of 10 s that it touches, and so does the time they are divided by. The ramp-up always counts, so a window that reaches into it is cut there.
- **Detection still sees everything,** also of the baseline, and whether an incident breaks a limit goes by all of the run too. Otherwise the symptom that explains the window would vanish. The chart keeps its lines too. The result says which time was really left out.
- Detection runs on every phase. Symptoms say which phase they belong to.
- The SLA verdict covers the whole run, with the result per phase next to it. If steady load passes and ramp-up fails, the report says exactly that.
- Never compare phases as if they were the same. Ramp-up is compared with the baseline's ramp-up.
- Ramp-up checks: errors or slowness that fade while load still rises (warm-up), the load level where things first break, and whether it recovers after.

**Detection in v0**

One detector finds spikes, bursts and change points, in fixed windows of 30 s. Its numbers are in `crates/analysis/src/limits.rs`.

- A **step** is a level with the ramp-up or climb before it. The last one also has the climb after it. A run without a level is one step.
- **Normal** is the rolling median at its best 5 minutes of the step, but at least 5 windows, or half of a shorter step. How much it moves is the scaled MAD of the same windows, or the usual change from one window to the next in the whole step, whichever is more. The best part is also the calmest, so alone it would take ordinary noise for a problem. For errors, the best step counts for all.
- Two windows in a row beyond the limit begin a stretch, two normal ones end it. It starts at the first window that was already 3 MAD and 20% off, and for errors also 1%.
- A request that fails at least half the time even at its best never worked. None of that is normal, so it is one incident for all that time.

| What is measured | Beyond the limit |
|---|---|
| Median of the samples that worked, per request and user action | 1.5 times normal, and 5 MAD and 50 ms above it. A window needs 10 samples, so it widens to 60 or 120 s, for the whole run or only where the request gets rare. |
| Their p90 | Twice normal, and 5 MAD and 50 ms above it. A window needs 20 samples. |
| Errors, without those that go back to another failure | 3 failures and 1%, and either 3 times normal or 20 points above it. A request that never has 3 failures in 30 s gets windows of 60 or 120 s. |
| Requests per active thread, per thread group | 30% below normal, on levels only. Windows in which most requests fail don't count. |
| SLA | One window of 60 s over the limit, with 30 samples, and 3 failures for an error limit. Two others in a row end it. |

- A response time or error limit that is broken over a **whole level**, by the verdict of its phase, is an incident even when no window shows it: what is always slow has itself as normal, and what runs rarely has too few samples in a window. There is one per user action, and levels in a row are one. It is left out when an incident already has such a sign for the user action in that level, or for what is inside it and is behind at least half. An error limit needs 3 failures that don't go back to something outside.
- **During the whole test:** a limit that is broken in at least 90% of the windows with enough samples and by the value of the whole run, is one incident from the start of the run to its end, and the card, the page and the report say so instead of a time. They show the value of the whole run, as the tables do. An error rate is without what goes back to another failure. A shorter incident with such a limit in it shows its own sign. These are the shortest windows of 1, 2, 5 or 10 minutes of which at least half have enough samples, and at least 3 of them, the first ones at the start of the test. When the first two are within the limit, the incident keeps the time at which it breaks.
- **What failed later** goes back to a failure in the time of the incident. An outage that began more than 30 s before an incident isn't counted as its cause.
- **Where most of it began:** when more than half of those later failures go back to one request, the incident has its name, its own failures with their most frequent code, and how many of the later ones go back to it. Otherwise it has no such number. Requests only, without guesses. The load generator's own failures, and what goes back to them, don't count. It only says what failed after what, never that a slow request made others fail.
- **Cut off:** when at least 20 failures of a request in an incident, and at least half of them, took the same time within 1%, and that is 1 s or more, the incident says after how long.
- **Error codes:** an incident about failures has the codes of its requests with their counts, those that go back to another failure apart, and the most frequent message of each. After an answer with 2xx or 3xx, the message is that of the assertion, otherwise that of the response.
- **The load generator's own failures** have `BindException` or `OutOfMemoryError` in their code: it had no ports or no memory left. After an answer with 2xx or 3xx, `BindException` in the message counts too: the page came, but a part of it could not be asked for. The result counts them for the whole run, and the page of the run says so above its figures.
- An outage in which no request alone has enough failures is an incident too.
- In ramp-down only errors and SLAs count, because everything else changes there anyway.
- A user action that the end of the test cuts off is left out. JMeter may count its pauses as response time.

**More users or a real problem**

- A response time that is out of line while there are over 10% more users than at its best is a note, "rises with users". It is an incident when it is also out of line for windows with as many users, 10% more or fewer, or when a limit breaks or errors rise.
- A step that is 1.5 times and 50 ms slower than the one before is a note too, "slower than the step before". Without over 10% more users, or when it is over in a later step with as many, it is an incident.
- What begins while users are added and ends before all of them are there is a **warm-up**. What is still there then is a **break**, given with the users at its start, and it recovers when it ends before the step does. A warm-up of response times alone is a note. A broken limit alone doesn't say with how many users it began, because its first window needs too many samples. Neither does what begins before the first answer, because only answers say how many users there are.
- What an incident lists isn't in a note for the same time.

**Against the baseline**

- The baseline is the run of the type "baseline" with the lowest number in the campaign. It is compared with nothing itself. Without one, or as long as it has no figures, nothing is compared. A run without a script is compared with nothing either. The result says which run was used.
- `redthread analyze` takes the run that `--baseline` names.
- Each phase is compared with the same one of the baseline: the first ramp-up with the first ramp-up, the second step with the second step. Elements are matched by the names from the thread group down, because an `ElementId` changes with every edit of the script.
- Worse is a median that is 20% and 20 ms slower, or an error rate one point higher, with 200 samples on both sides. Each worse phase is one incident.
- Better is the same the other way round: the baseline would be worse than this run. It is listed, and is no incident.
- The output says how many requests and user actions could be compared, and which phases couldn't.
- **Noise floor:** the longest level of the baseline is cut into five equal parts. How far the median of a request moves between them is what it does on its own. The page gives the middle value of all requests, and a note beside a slower or faster median that differs by less than that. It hides nothing and changes no verdict, because two whole runs usually differ by more. Without a level of 5 minutes, or with fewer than 30 samples in a part, it says nothing.
- **Runs that differ as a whole** have no noise floor and no such notes. That is so when at least 90% of 3 or more requests moved by over 5% in the same direction, or when a typical one of them moved by over 20%. Less than 20 ms is no change. The page then says that almost every request got faster or slower, or that the runs differ. Each request counts with its median in the phase with the most samples in both runs.
- When the peak users differ by over 10%, the comparison is only for information. The output also says when the scripts differ. It compares what they say, so a script out of a ZIP is the same as a loose one.

**Worth a look:** a run says by itself what stands out, also without limits. Each clue has its numbers, how sure it is and what would speak against it, and never says "because". Silence is the default.

- **Hidden limit:** over 20% more users, but less than 5% more requests per second, with under 5% failures in both. At least 70% of the longer time that each user needs for a request has to come from the response time, so a test that a timer paces stays silent. Each request is compared with itself, so a slow one that only starts later isn't taken for waiting. The level with the most users is compared with the lower ones, and the highest throughput of any level counts, because it can fall again. Without a second level, the ramp-up with 60 to 80% of the users is compared with an equally long time from 95% on, which can reach into the level. Each side needs 60 s and 200 requests.
- **What the slow ones share:** in the time of each incident, up to ten, and on the longest level, the slow samples of a request are compared with all of the same request. Slow is longer than 90% of its samples outside the incident, or on a level longer than 90% of them in it. In an incident about errors, the failed ones count instead. The clue comes when one load generator, one results file or up to three users with the most of them have at least 60% of the slow ones, 30 points more than their share of all, with 50 slow ones, and in both halves of the time, and when it is also 20% and 50 ms slower than the rest on average. Each time gives one clue, for the request with the most, and the same place isn't said twice. A load generator only has a name in remote mode and with a script.
- **A pod or a cluster** isn't in the results, but a tester can save it: an extractor reads its name from a header of the answer, and JMeter's `sample_variables` writes it as an extra column. The first column of a CSV with a header that JMeter doesn't write itself is kept with each row, and becomes one more place that the slow ones can share. Only requests that worked count for it, because a failed one can carry the pod of the one before. A column whose name looks like a credential is never kept, and the next one counts instead. After 50 different values in a file, no more are kept, and the column is no place. When something else stands out and there is no such column, the box says how to add one.
- **Regular spikes:** on the longest level, all requests of each 10 s are looked at together. One is slow at 3 times its own median and 50 ms above it. A spike is a time of up to 60 s in which 20% are slow, of at least 10. The clue needs 5 spikes, with gaps between their starts that are all within 10 s or 10% of the middle one and at least 30 s. It stays silent when 20% more requests start in the spikes or in their first 10 s, because then the test sends in waves.
- **Failures that come back:** on the longest level, the failures of each request are put together into moments, each with at least 3 failures, 2 minutes long at most and with less than 30 s between two of them. The clue needs 3 moments, with gaps between their starts that are all within 10 s or 10% of the middle one and at least 60 s and 4 times as long as each moment, and 80% of the failures of the request inside them. Failures that go back to another one don't count. It names the request with the most, with the times and the codes.
- **Slow drift:** a longest level of 15 minutes or more is cut into six equal parts. A request drifts when its median rises by 10% and 20 ms from the first to the last, four of the five steps go up, and none has more than 40% of the rise. Each part needs 50 samples. The clue names the request that rose most.
- **Where the time goes** is no clue but a box of its own: the average of the five requests that took the most time altogether, split into connecting (`Connect`), waiting for the first byte (`Latency` without `Connect`) and the rest. Only requests that worked count. A request is left out when more than 5% of its samples don't say it. A latency of 0 says nothing, because JMeter writes it for scripts.
- `testgen` makes runs for these with `--trouble`. They have no expected file.

**How much it takes:** the highest load at which a run still kept its limits, and what went wrong first above it. It only says what was measured, never a number between two loads.

- Only levels count, the steps and steady phases where the users really stayed. Ramp-ups and climbs are never the answer, and neither is what comes after the last level within 5% of the most users, because it can still suffer from before.
- Levels with the same users, give or take 5%, are one load, as bad as the worst of them. They are looked at from the fewest users to the most, and the answer is the last one that kept its limits before the first one that didn't. A higher one that kept them again never raises it.
- A load didn't keep them when a limit is broken in its phase, when an incident about errors, limits or response times lasts until its end, or when a slow drift lies in it. It kept them when at least one limit is kept and no more than that couldn't be checked. Otherwise, it is skipped.
- Nobody can say without a level, without users in the results, without a script, or when the load generator itself had problems. Those in its log aren't in the result, so the page and the report look there too. Without limits, only the highest load that was held is named.

**Release after release:** how the same test of a project went from run to run, from the summaries that every analysis stores. The project page shows it to editors.

- Two runs are the same test when 80% of the outermost user actions of each have the same names in the other, and their users on the highest level differ by at most 10%. The script file may differ, and the page says so. Runs without a script are left out. A test shows from 3 runs on, with its newest 12, and the two with the newest runs show.
- Each line is the median of the samples that worked in the level with the most users, for user actions with at least 200 of them in 3 runs.
- Something gets slower step by step when it did over the newest 4 or more runs, by 20% and 20 ms in all, although no single step was that large. The rise is at least twice what the action moves on its own, three quarters of the steps go up, the last one too, and none is more than half of the rise. It never says why.

**Grouping:** stretches that share at least half of the shorter one become one incident, shown as one symptom node listing the affected transactions. Forty slow requests must not make forty cards. What lasts for a whole level, give or take a minute at each end and a quarter of it, is only joined with what does too, and a limit that is broken for much longer than something else is an incident of its own. Failures explained by an earlier failure are stacked under it ([script-model.md](script-model.md)).

- The error limit of a user action goes with the failing request in it that explains at least half. It joins nothing and is no incident beside it. Without such a sign, the limit is the incident, and each request with a fifth of the failures is named with it.
- The worst sign names the incident: errors, then SLA, latency, throughput.
- Up to 2 minutes is a spike, longer is a burst, and until the end of its phase is a shift. The end of a ramp-up or climb doesn't count, unless the run ends there.
- An incident breaks a limit of the run only when one of its elements also breaks it in the time of the incident: by a sign for the limit, by its error rate in that time, or by the verdict of a phase inside it.
- First come incidents behind a broken limit of the run, then those that break one for a while, then the rest, each by affected samples.

## Traps that compile and still give wrong results

- Percentiles averaged across buckets
- Seconds, milliseconds and nanoseconds mixed up
- CSV timestamps without a timezone. Offer the field at upload, guess when it is empty, tag the guess, and store UTC.
- JMeter's `timeStamp` can be the start or the end of a sample, depending on `sampleresult.timestamp.start`. Make it an import setting.
- Transaction Controller rows counted together with their child requests. This inflates throughput and error counts.
- Phases mixed without saying so, or a problem hidden because it was in ramp-up
- Lag with the wrong sign
- A label with a variable treated as fifty separate requests
- Skipped requests counted as healthy
- Correlation presented as cause. Under load, everything rises together.

## Reconcile

1. The user clicks Reconcile, or an agent starts it through MCP. While a file of the campaign is still read or a run analyzed, it is refused and names them. Without a new result, nothing is written.
2. What was measured goes straight on the board: a card for each new incident, and new numbers on the cards that are there. What a person wrote stays.
3. What follows from it for sure is only suggested: that a card shows the same problem as in an earlier run, and that a card can go because its incident is no longer in the results of its run. A cause that the failures point at is suggested too ([domain.md](domain.md#what-an-ai-or-algorithm-may-do)).
4. The answer has facts, such as a problem that is inside its limit in a newer run. That changes no card, because the older run still had it.
5. One `AgentRequest` for the whole board is left for the user's AI, which gets the same facts. A second one isn't added while the first waits.
6. The AI goes through the board and the runs, and suggests the rest: links to add, hypotheses weakened, nodes to merge, times to set.
7. The user accepts or denies each one.
