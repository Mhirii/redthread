# Domain model

Campaigns, runs, nodes, links, visibility, undo, deletion, and the core schema.

```
Workspace
  Project
    Campaign            one board each
      Run               baseline | load | stress | scalability | other
        Source files    one JMX, one or more JTLs, JMeter logs, metrics CSV, traces, screenshots
```

- A campaign groups the runs behind one report, for example a week with baseline, two average load tests, stress and scalability.
- A single-run investigation is a campaign with one run. There is no special case.
- The board has a run filter. Selecting one run fades out the others.
- The baseline is the reference for comparing the other runs.
- **Each run keeps its own JMX**, because scripts change during a campaign. Identical files are stored once per project. If two runs being compared have different JMX files, the comparison says so. In v1, the difference becomes a Change card, and renamed labels can be mapped to each other.
- **A run can hold several JTLs and logs**, for distributed tests. Each file records which injector it came from and a clock offset, zero by default. Measuring and correcting the offset waits for v1.
- **A run has a number in its campaign**, given once and never again. Its name and type can come later, because files can be dropped before anyone says what the run is.
- A project's name is unique in its workspace.
- Roles are view, edit and admin, granted on a workspace or a project. **Someone with both gets the higher one.** A role on a project alone shows that project and nothing else: not the workspace, not even its name. Creating and renaming projects, campaigns and runs takes edit. v0 stores the role and checks it in the service layer; the management UI can wait.
- Every table holding workspace data carries `workspace_id`, so a workspace can become a tenant later.

## Visibility

Every node, link, conversation and file has one of three levels:

| Level | Who sees it |
|---|---|
| Public | Everyone with view access or above |
| Internal | Editors and admins |
| Private | Only the person who added it, and AI acting for them. Not even admins see it in the app. |

The app says "Client" where the docs and the code say "public". It is the same level.

- **New items start as internal**, including symptoms the algorithms put on the board and problems. Notes are the exception: they start private. Nothing reaches a viewer until an editor makes it public (see Making something public).
- Clients only ever get the view role.
- Only the owner can change a private item. Editors can switch the rest between public and internal. Only the person who added an item can make it private.
- A problem's name is published like a card. A problem that holds only cards you can't see doesn't exist for you.
- Suggestions and discussions take the level of what they are about, except that those about a public card stay internal. Otherwise clients would read text nobody checked. One about something private is only for its owner.
- A link is never more visible than the two nodes it joins, and a file never more than the item it belongs to.

**Making something public**

An item becomes public only when both are true, and the server refuses otherwise:

1. **It is verified.** A person checked it and marked it so; the item records who and when. Hypotheses and root causes must also be confirmed. A link counts as verified once a person accepted it.
2. **An engineer chose to publish it.** Never an algorithm, an AI or a default. No token permission changes this, not even `approve`.

If the content of a public item changes, a person has to verify the change before viewers see it. Until then they keep seeing the last verified version, which is stored next to the new one.

Everyone above viewer is told this rule where it matters: a short line next to the visibility switch, and in the publish dialog. The dialog shows what the client will see, including links and red threads that become visible with it, and warns that something already seen can't be taken back. Several items can be published in one go, with one dialog.

**When an AI wants something public,** it can only ask. The request is direct, with no filler, and has four parts:

- **What:** the exact item and what the client will read
- **Why:** the reason to show it, in one or two sentences
- **Impact:** what it means for us, stated plainly, including who will look responsible
- **If it stays hidden:** what the client report will miss or get wrong

Example:

> **Publish "Injector 3 ran out of heap at 14:31"?**
> **Why:** it explains the 14:31 spike. Without it, the spike looks like an application problem.
> **Impact:** your team will look responsible for an invalid test window, and the client may ask for a rerun at your cost.
> **If it stays hidden:** the report can't use the results from 14:28 to 14:40, and must not blame the application for them.

The AI gives this in the chat and files it as a request. The engineer publishes with one click in Redthread. A "yes" typed in the chat isn't enough, because the server can't tell it from the agent saying so. If the engineer says no, the AI doesn't ask again unless new evidence changes the case.

**Hidden means never sent.** The server filters in the service layer, so the UI, the API, MCP, live updates, exports and file downloads all follow the same rule. Hiding something in the browser doesn't count. That includes the indirect ways to notice it:

- Counts on evidence stacks, on problems and in "For you" only count what that person can see.
- The history of a card says who, when and what kind of change, never the change itself. Only the team also reads the reason for ruling it out, and of a suggestion its model, how sure it was, the cards it rests on and the reason for a no. It starts with "appeared" for whoever couldn't see the card before.
- A suggestion can rest on a card that others can't see. They get it without that card, on the board, live, in the history and after an undo, and nothing says that one is missing.
- History and live updates skip hidden changes. Viewers get no position numbers of the board, so there are no gaps to notice.
- A viewer asking for a hidden item gets the same "not found" as for one that never existed.
- Red threads are drawn per person from the items they can see. For a client, a thread across an internal hypothesis runs between the visible cards. See [Red thread](#red-thread).
- Of a campaign, a viewer gets its name and what is public on its board. They learn of a run only through a public card: its name and type, and its number only when it has no name. The number of any other run would tell how many there are. The limits of a campaign are left out.
- Whoever stands behind something public, as its author or by checking it, is named to viewers too. So is the day it was added.
- Viewers get no raw files, SQL or run-wide data, only what is on public cards. Otherwise they could find a hidden problem in the data itself.

## Searching a project

One field on the page of a project finds its cards and files by what is in them (`crates/core/src/search.rs`). There is no index and no text search in Postgres: the boards and the rows of the files go through one rule, which is enough for a few hundred files.

- **A card** is found by its title and text, the names of what it affects, its codes with their messages, the text of evidence and the name of the file it shows. **A file** by its name, the names of its curves, and the most frequent messages of a log. Both also by the names of their run and campaign.
- **Every word must be there,** in any order, also inside a longer one. Capital letters and accents don't matter, and an s or x at the end is dropped. About 20 words in French and English count as equal.
- **A number stands alone:** 503 isn't found in 15032. A comma in it is a point.
- Those with every word in the title or name come first, then the newest, at most 30 cards and 30 files.
- **Cards go through `visible_to` first.** A viewer gets cards only, as they last were checked, and isn't told of files. A picture is only found through a card that shows it.

## Undo and redo

- Ctrl+Z and Ctrl+Shift+Z, plus buttons. It covers every board change: moves, edits, links, statuses, accepting and denying.
- Undo adds a new op that reverses the old one. History is never erased, so undo shows in it too.
- You undo your own changes only, including what your AI did for you. A batch accepted together is undone together.
- What your AI fills in, a sentence, side or time that was open, is undone and redone with your newest change to the same content. A move or a new level isn't one. Without such a change, it is a step of its own. The log alone tells what was filled in, so nothing about it is stored.
- Filling something in doesn't end redo, unless redo would put back the same content.
- If someone changed the same part of an item since, undo stops and says who changed what, instead of overwriting them. The parts are its content with its check, its place, and its level, so a colleague moving a card doesn't stop you from undoing its title. If the item is hidden from you now, it doesn't say who.
- It also stops when the board would no longer be valid, for example when someone linked to the card you are about to undo.
- Making something public is not undoable this way, because someone may have read it. Ctrl+Z skips it, and the item has to be made internal on purpose. Undo never makes anything public: a public card that was removed comes back internal.
- Undoing a check takes the check away, but the board still remembers that there was one, so an AI can't remove the item. Undoing an accepted link removes the link, and then there is nothing to remember.
- After a redo, only the redo can be undone, not the first change again.
- A suggestion leaves nothing to undo. You take it back by denying it. After an undone yes, no or withdrawal it waits again, except after a yes to a publish request. The reason for a no is a step of its own.

## Deleting a project

- **Banish:** the project disappears for everyone, and open pages of it end. Its admins can bring it back for 30 days (`BANISHED_RETENTION_DAYS`). Then it is obliterated, in the name of the person who banished it. Its name stays taken until then, and what is being read or analyzed is finished.
- **Obliterate:** gone at once and for good. Admins only, after typing the project's name.
- Obliterating removes rows, op log, conversations, files in S3, Parquet, local caches and queued jobs. A job verifies that nothing is left and reports it. When something is, the project stays hidden and the job tries again. Old file versions stay, so the bucket [must not keep any](../README.md#file-storage).
- What stays is one line with the project's ID, who did it, when it was asked for and when it was done. No name and no content.
- Backups made earlier still hold the data until they expire, and the dialog says so. After a restore, the list of obliterated IDs is applied again, so a dead project doesn't come back.

**The words**

Humour is welcome here, with one rule: the dialog states the facts plainly first, and the joke comes after. Nothing funny when something fails.

*Banish*

> **Banish "Checkout Q3"?**
> It disappears for everyone. You have 30 days to bring it back.
> [Banish it] [Let it stay]

- Done: "Checkout Q3" has been banished. It's somewhere cold, thinking about what it did.
- Brought back: "Checkout Q3" is back from exile. It doesn't want to talk about it.

*Obliterate*

> **Obliterate "Checkout Q3"?**
> This permanently deletes 12 runs, 214 cards and 8.3 GB of files. It can't be undone. Backups keep a copy until they expire.
> Type the project's name to confirm.
> [Obliterate it] [Spare it]

Done, one at random:

- "Checkout Q3" has been obliterated to oblivion. Oblivion left no forwarding address.
- "Checkout Q3"? Never heard of it.
- "Checkout Q3" has been obliterated. No body, no case.
- The evidence is ash. The witnesses are ash. "Checkout Q3" is ash.

The name appears only in this message, on the admin's screen. It is not stored.

If the deletion fails: "Not everything could be deleted. The project stays hidden and we will try again. Details: ..."

## Node types (fixed)

| Type | Meaning | Runs | Colour and icon |
|---|---|---|---|
| Symptom | Something observed: SLA breach, spike, error burst | Exactly one | Orange, a pulse |
| Evidence | Chart, metric, trace, screenshot, log | One, or none until someone works it out | No card of its own, see below |
| Hypothesis | Possible explanation | One or more | Purple, a light bulb |
| Root cause | The confirmed origin | One or more | Red, a pin |
| Recommendation | What to fix | Any | Green, a check |
| Change | Something changed between runs, e.g. "pool raised to 50" | Between runs | Teal, two arrows |
| Open question | Something only a person or an agent can answer, or missing evidence to fetch. A dashed card on the board ([script-model.md](script-model.md#asking-the-user)). It can name a run and an element of its script | Any | Yellow, a question mark |
| Note | Anything else | Any | Grey, lines of text |

Hypothesis status: `open`, `confirmed`, `ruled_out`. Ruling out needs a reason. A root cause is open or confirmed. A card never starts confirmed, and a hypothesis that becomes a root cause, or the other way round, is open again. In the app, one press makes a hypothesis a confirmed root cause, as one step for undo. It is refused while another hypothesis or a change is linked as its cause.

**What a symptom holds.** All of it is on the card, so nothing about a hidden card has to be looked up elsewhere.

- Its number and its limit, or what is normal in the same run when no limit was broken. Also the number without the failures it explains, and one value per run.
- The error codes of the requests that failed first, and apart from them those of the requests that failed later and need them. Each has its number of failures and its most frequent message, and the card shows the first code. Also after how long requests were cut off, when they were.
- The names of the requests and user actions it is about, and the phases it was in, each with its kind and time range.
- The failures it explains, each with its name, how many samples failed and how many never ran. A request without a script has a name but no script element.

Only algorithms fill in names, phases and explained failures.

**Problems of the load generator.** "Put on the board" also gives each kind of problem in the run's JMeter logs one internal symptom, in a problem of its own, with up to 20 lines of the log under it. The opened card of another symptom of that run names it when their times overlap. Once a person removed it, it doesn't come back.

**Time left out of the numbers.** A hypothesis or root cause can name a run and a time range whose results can't be trusted. It counts only while the card is confirmed and not private, because otherwise everyone's numbers would change and nobody else could see why. A person sets it: an AI or algorithm can only suggest it, and no permission lets an AI accept it, because it changes numbers a client reads. For the same reason an AI can't confirm, reopen, remove or make private a card in a way that changes which results count. What it leaves out is in [pipeline.md](pipeline.md).

**Evidence** is a node in the data. On the board it is a file, stacked under each card it is linked to. The app draws it from a short spec, which names the file and the lines, columns or time range to read. The app reads the values itself, so a drawing can't show something the file doesn't say. A screenshot is shown as it is. A side that nobody chose stays open.

## Link types (fixed)

| Type | From | To |
|---|---|---|
| supports | evidence | symptom, hypothesis, root cause |
| contradicts | evidence | hypothesis, root cause |
| about | evidence that takes no side | symptom, hypothesis, root cause, open question |
| causes | hypothesis, root cause | symptom, hypothesis |
| fixes | recommendation | root cause |
| answers | evidence | open question (closes it) |
| recurs | symptom | symptom in another run |
| affects | change | symptom, evidence, hypothesis |
| needs | symptom, hypothesis, root cause | open question. The card depends on the answer. |

`core` validates these pairs. `causes` is always stored as cause to effect, and circles are refused, as are links from a card to itself and doubles. Two evidence links between the same card and file are doubles even when they take different sides.

A person is only told about links they can see. So a private link can still close a circle or repeat another for its owner, and code that follows links must not loop on one.

Links to a ruled out card are allowed in the data. The screen refuses them.

## Red thread

A red thread is a path of accepted `causes` links from a root cause to a symptom, where every hypothesis and root cause on the path is confirmed.

Example: missing index → pool exhausted → slow checkout.

It is computed from the board, never stored as its own object, so it cannot go stale. `threads` in `core` and `threads.ts` in the browser follow the same rule, and one set of cases checks both.

**A client gets pairs instead of `causes` links.** Beside their board, the page and its live updates hold one sorted list of "from" and "to":

- The public `causes` links between cards that they see.
- For each thread whose root cause and symptom they see, a pair across the internal hypotheses on the way.

Nothing tells the two apart: not an ID, an author, a reason, the order or the history of a card. The browser draws the client's threads from these pairs.

- Public cards and links count as the client sees them, so an unchecked edit changes nothing. An internal hypothesis counts as it is now, so reopening it takes the thread away.
- With an internal root cause or symptom there is no thread. A public link between two public cards still shows.
- An internal link between two public cards stays hidden, and no thread runs along it.
- **A thread over a private card or link** exists only for its owner. The server never makes a pair across one.

## Problems

A problem is a named group of cards about one thing that went wrong.

- Every card is in exactly one problem. Evidence isn't a card, so it follows the cards it is linked to.
- Creating, renaming, moving and merging problems are ops like any other. A new incident starts a problem or joins an existing one: that of the newest card with the same signal about the same user action, in any scenario and run. A number in front of the name doesn't count, so `S02_03_Login` and `S04-03 - Login` are the same.
- **Position:** a card's place is relative to its problem, and optional. Empty means the board arranges it, set means a person placed it. Arranging therefore writes nothing to the op log, and never moves a card that someone placed.

- Merging keeps the name of the problem you merge into and clears the places of the cards that move.

## What an AI or algorithm may do

Everything they want to change is a suggestion, except this:

| Who | Without asking | Accepts suggestions |
|---|---|---|
| AI, for a person | Add a note, private unless it says otherwise. Make something less visible, unless that changes which results count. Fill in a sentence, side or time that is still open. Write report text. Deny a suggestion, with the `approve` permission. | Only with the `approve` permission. It can then confirm a hypothesis or root cause, so that v0 works through MCP alone. Never one that publishes or that changes which results count. |
| Algorithm | Add symptoms and the problems they go in. Update a symptom's measurements, time, phases and affected requests. Add an open question, and a `needs` link to one of its own. Add evidence that points at lines of a file, and hang it under a symptom of its own, without a side. Take back suggestions. Write report text. | Never |

**Neither ever replaces or removes what a person entered,** whatever the permission: not a title, a text, a value, a decision, an answer, a place, a link or a report paragraph. Neither ever removes something a person once checked or published, whatever happened to it since: the board remembers it. Accepting a link counts as checking it. A link that the AI's user can't see still goes with its card, because a refusal would give it away. An AI can't change a checked card or problem either. An algorithm can still update a symptom's measurements, and then a person checks it again. For the rest, an AI suggests it and a person accepts.

- The board remembers this per field. It follows who wrote the value, not who accepted it. A decision or an answer that a person accepted is theirs too.
- Saving a value again is how a person confirms what an AI filled in. In a form with several values, only the ones they changed become theirs.
- A place on the board always counts as a person's.
- An empty field is open again, except a decision: reopening a card is one too.

**Report paragraphs**

- Only the report's own functions write or remove them. The route for changes, suggestions and every MCP tool that changes the board are refused.
- Each keeps the fixed sentence behind it, as it was when the text was written. A person who writes exactly that sentence gives the paragraph back, and then an algorithm or AI may change it again.

**Suggestions**

- Whoever accepts a suggestion is the author of the change and can undo it. The item also names who suggested it.
- A suggestion can hold several changes. All of them happen or none.
- It can't confirm or rule out a card it adds, or change something and then publish it.
- It goes stale when something it touches is removed or its content changes. Moving a card doesn't count. A stale one has to be made again.
- It keeps four facts about where it came from: the model, as the agent gives it with its call, how sure its author is (low, medium or high), the cards it rests on, and why someone said no. The history of a card shows them.
- It rests only on cards that are on the board and that its author can see. A change to one of them doesn't make it stale.
- The app offers a line for the reason after a no, and only who said no can fill it in. An agent gives the reason with its no.
- It keeps the position at which it was decided, so that an AI can tell what is new since a no.
- An algorithm can withdraw a suggestion that still waits: its own, a stale one of another algorithm, or one from the AI of the person who started it, as when a Reconcile is taken back. That is neither a yes nor a no.
- Only a person can undo and redo.

**Hypotheses from failures and metrics**

"Put it on the board" and Reconcile also suggest a cause for an incident whose failures point at one: a hypothesis with a `causes` link to its symptom. The first rule that fits counts. Failures that go back to another one don't.

| Seen | Hypothesis | Sure |
|---|---|---|
| At least half took the same time | Something gives up after a fixed time | High |
| At least half are a `BindException` or an `OutOfMemoryError` of JMeter | The load generator ran out of ports or memory | High |
| At least half are 429 | A rate limit refuses requests | High |
| At least half are 502 or 504 | A gateway gave up on what is behind it | Medium |
| At least half are 503 | The service was overloaded or down | Low |

When only one request of a symptom gave up after a fixed time, that doesn't explain the others. The hypothesis then goes to the card of that request at that time, and nowhere without one. The same hypothesis comes up once in a run: for the card where it explains most failures.

Besides, a metric of the run that reached its highest value at most 5 minutes before an incident about slowness or errors, with as many users, and stayed there, gives "{metric} was at its limit". It is medium sure, or low when both began at the same time. An incident gets two of them at most.

What stands out in a run ([Worth a look](pipeline.md)) gives one too, when a symptom of the run is at its time. It is linked to the one that overlaps it most. Without one, it stays on the run page.

| Seen | Hypothesis | Sure |
|---|---|---|
| Hidden limit | Something is full: a pool, the CPU or the load generator | Low |
| Most of the slow or failed ones came from one load generator or file | The load generator is slow, not the application | Medium |
| Regular spikes | A scheduled job slows it down | Medium |
| Failures that come back regularly | A scheduled job or a time limit makes it fail | Medium |
| Slow drift | Something fills up during the test | Low |

The card says what was seen, and what would settle it. A rule is quiet when the same suggestion for this card waits, was accepted or was denied. One that waits and went stale is taken back, and a new one takes its place. It is found by its title, so titles hold no numbers.

## Time

- Every symptom belongs to one run, and evidence to one or none yet. Both have a time range, or none yet.
- A screenshot's time can come from, in order: a human, the card it was dropped on, the file name, or AI reading the image. It can also stay empty.
- A node without a time stays on the board with a small "no time" tag, and correlation treats it as weaker.
- AI can fill an empty time or flag a wrong one. It never overwrites a time set by a human. New measurements leave such a time alone too.

## Core schema

The types are in `crates/core/src/`, and TypeScript gets them in `web/src/generated/board/`. They aren't repeated here.

| What | Where |
|---|---|
| Problems, cards, links, report paragraphs, suggestions | `item.rs`, `node.rs`, `link.rs`, `paragraph.rs` and `proposal.rs` in `board/` |
| Every change that can be made, and how it is stored | `board/op.rs`, `board/record.rs` |
| Who may do what | `board/who.rs` |
| The other rules | `board/rules.rs` |
| What each person sees, and what changed for them | `board/visible.rs` |
| What happened to a card, as each person may know it | `board/history.rs` |
| Messages and requests to an AI | `board/conversation.rs` |
| IDs, time, amounts | `access.rs`, `time.rs`, `board/ids.rs`, `board/amount.rs` |

IDs are 128 bits, written the way UUIDs are. `core` has small types of its own for them and for time, because `uuid` and `jiff` declare dependencies that do I/O. `service` converts. No fractions are stored: reading them back can change the last digit, and a replayed board would no longer equal the stored one.

**How a change works**

- `change(board, batch, action)` checks every rule, and makes all the changes of a batch or none. It gives the new board and the records to store.
- `apply(board, record)` replays one record without checking the rules again, so a stricter rule later never breaks an old board.
- `undo` works for every kind of change, because each record holds the parts it replaced. Those never leave the server. Redo is the undo of an undo.
- `core` fills in who, when and every mark itself. What the caller sends there is ignored, except that it may say a time comes from the data, a file name or another card.
- `visible_to(board, viewer)`, also a pure function in `core`, gives the board as one person may see it. Every read goes through it. `changes` compares two of those boards, for the open pages.
- A client gets an item as it was last checked, without what tells how it was made: which AI, whether something was a guess, positions in the log, the file or query behind a drawing, and values of runs that no public card is about. What is normal comes from the symptom's own run, so it stays. A problem without a public name comes with an empty one.
- `core` believes that `Actor::Person` is a person signed in to the app. Only build one from a browser session, never from an MCP token.
- The current board is stored next to the op log, in `boards` and `board_records`, so loading never replays everything. One that an older format wrote is replayed from its records.
- `service` checks what `core` can't know: that the runs and files a change names are in this campaign. A person can't name parts of a script or phases, only algorithms can.
- Every batch has an ID that its sender makes. The same batch sent again is done once.

**The stored format**

- Records are JSON and are never rewritten. Names in them are never changed or reused.
- Each record carries its format number, now 5. Once the first format is in use, any change raises it, even a new optional field.
- Format 2 added the link `needs`. Format 3 added names, skipped samples, phases, what is normal, and the number without explained failures to symptoms. Format 4 added the model of an agent, how sure a suggestion is, what it rests on, where it was decided, why someone said no, withdrawing, the time, phases and requests that come with new measurements, and the run and script element of an open question. In older records these are empty. Format 5 added the fixed sentence of a report paragraph, and names its scenario instead of giving an ID. In older records the new fields are empty, and an old scenario ID is read as a name. Format 6 added the error codes of a symptom and when its requests were cut off.
- `read_record` upgrades older records as it reads them, and refuses one that is newer than it knows. So a release first learns to read a new format, and the next one writes it. Nobody uses the app yet, so formats 3 and 4 were read and written by the same release.
- `crates/core/tests/format/` keeps one file per format, with every kind of record and the board they give. A file there is never edited, only a new one added.

**The script types.** Those down to `ResponsePart` are in `script.rs`, the rest in `dependency.rs`:

```rust
/// What the JMX says will happen. Belongs to one JMX file, not to a run.
pub enum ElementKind { ThreadGroup, Transaction { parent_sample: bool }, Controller, Sampler }

pub struct ScriptElement {
    pub id: ElementId,
    pub parent: Option<ElementId>,
    pub kind: ElementKind,
    pub name: String, // as written, e.g. "Get product ${id}"
    pub enabled: bool,
    pub is_user_action: bool,
}

/// `value` is what the script gives, following its own variables and the default of
/// `${__P(threads,10)}`. `None` when only the test itself knew.
pub struct Setting<T> { pub value: Option<T>, pub written: String }

pub struct GroupLoad {
    pub element: ElementId,
    pub stage: Stage,
    pub on_error: OnError,
    pub shape: Option<LoadShape>, // None for kinds with a shape of their own, such as plugins
}

pub enum Stage { SetUp, Main, TearDown }
pub enum OnError { Continue, StartNextLoop, StopThread, StopTest, StopTestNow }

pub struct LoadShape {
    pub threads: Setting<u32>,
    pub ramp_up: Setting<Duration>,
    pub loops: Setting<Loops>,
    pub delay: Option<Setting<Duration>>, // both only with a schedule
    pub duration: Option<Setting<Duration>>,
}

pub enum Loops { Forever, Times(u32) }

pub struct Assertion {
    pub name: String,
    pub on: Option<ElementId>, // every request under it, or None for the whole test plan
    pub results: CheckedResults,
    pub check: Check,
}

/// The nested ones are redirects, embedded resources, or what a parent sample holds.
pub enum CheckedResults { Own, Nested, Both }

pub enum Check {
    Response { of: ResponsePart, how: Comparison, negated: bool, any: bool, texts: Vec<String> },
    Duration { at_most: Setting<Duration> },
    Size { of: ResponsePart, bytes: Setting<u64>, order: Order },
    Query { language: QueryLanguage, of: ResponsePart, query: String, expected: Option<Expected>, negated: bool },
    Script,
    Other(String),
}

pub enum QueryLanguage { JsonPath, JmesPath, XPath }
pub struct Expected { pub how: Comparison, pub text: String }
pub enum Comparison { Substring, Contains, Matches, Equals } // the middle two are regular expressions
pub enum Order { Equal, NotEqual, More, Less, AtLeast, AtMost }
pub enum ResponsePart { Whole, Body, Code, Message, Headers, Url, RequestHeaders, RequestBody, Variable(String) }

/// How we know something. Anything but Static and Human is shown as a guess
/// until the JTL check or a human confirms it.
pub enum Provenance { Static, Pattern, Ai { agent: String }, Human }

pub enum JtlCheck { NotTested, Consistent, Contradicted }

/// `to` reads a variable that `from` sets, itself or through a script.
pub struct Dependency {
    pub id: DependencyId, // from both elements and the variable
    pub from: ElementId,
    pub to: ElementId,
    pub variable: String, // the one `to` reads
    pub provenance: Provenance,
}

/// What one run says about a dependency. Two runs can share a JMX, so it's kept per run.
/// `JtlCheck` is worked out from the counts.
pub struct Outcomes { pub runs: u64, pub failed: u64 }

pub struct DependencyCheck {
    pub dependency: DependencyId,
    pub after_failure: Outcomes, // of `to`, after `from` failed
    pub after_success: Outcomes,
}

/// Times that `element` never ran because `because_of` failed and ended the iteration.
pub struct Skipped { pub element: ElementId, pub because_of: ElementId, pub times: u64 }

/// Something code could not work out, e.g. what a Groovy script sets.
pub struct ScriptGap {
    pub element: ElementId,
    pub content_hash: String, // cache key for the answer
    pub excerpt: String,      // secrets already scrubbed, at most 64 kB, empty for a script in a file
}
```

**The analysis types** are in `analysis.rs`:

```rust
/// Rows of user actions hold the time of their requests, so the two never add up.
pub enum SampleKind { UserAction, Request, Unknown }

pub struct Percentile(u8); // 1 to 100

pub enum SampleOf { Element(ElementId), Label(String) } // a label that no element has

/// The samples of one element in a part of a run. Average, error rate and throughput
/// are worked out from the counts.
pub struct Figures {
    pub of: SampleOf,
    pub kind: SampleKind,
    pub samples: u64,
    pub failures: u64,
    pub consequences: u64, // go back to a request outside the element, or to an outage
    pub total: Millis,  // all response times added up
    pub length: Millis, // how long the test ran in this part
    pub percentiles: BTreeMap<Percentile, Millis>,
}

pub enum PhaseKind { RampUp, Steady, Step, Climb, RampDown }

pub struct Phase {
    pub kind: PhaseKind,
    pub window: TimeWindow,
    pub users: u64, // on a level how many there are, else the most at one time
}

/// Whether the script or the active threads gave the phases.
pub enum PhaseSource { Plan, OffPlan, Threads, Unknown }

pub struct Phases {
    pub phases: Vec<Phase>, // one after the other, over the whole run
    pub source: PhaseSource,
}

/// What a person sends and we store: all edges between the phases, and the guess they are for.
pub struct MovedEdges { pub edges: Vec<Timestamp>, pub guess: Vec<Phase> }

/// Set aside when they were moved for other files, settings or kinds of phases.
pub enum Edges { Guessed, Moved, SetAside }

/// By label when there is no script that can be used.
pub enum GroupedBy { Script, Label }

pub struct MeasuredPhase { pub phase: Phase, pub figures: Vec<Figures> }

/// 10 s of a run.
pub struct TimePoint {
    pub at: Timestamp,
    pub users: Option<u64>,
    pub p90: Option<Millis>,
}

/// What breaks its limit most, or else the user action with the most samples.
pub struct MainAction { pub of: SampleOf, pub kind: SampleKind, pub points: Vec<TimePoint> }

/// A run against the limits of its campaign.
pub struct Judged {
    pub verdicts: SlaVerdicts,
    pub detected: Detected,
    pub against: Option<Compared>, // `None` for the baseline, and without one that has figures
}

/// An element that the result is about.
pub struct NamedElement {
    pub id: ElementId,
    pub names: Vec<String>, // from the thread group down
    pub is_transaction: bool, // a user action in no other one, or a request in none
}

/// The whole run, or one of its main thread groups.
pub struct Scenario {
    pub name: Option<String>, // `None` for the whole run
    pub actions: u64,         // how many different user actions it has
    pub share: Option<Ratio>, // of the planned users
    pub points: Vec<ScenarioPoint>, // of the same samples as `all`
    pub all: Option<Totals>, // its outermost user actions, or its requests without any
    pub rows: Vec<ScenarioRow>, // in the order of the script
}

pub struct ScenarioPoint {
    pub at: Timestamp, // the start of 10 s
    pub users: Option<u64>,
    pub average: Option<Millis>,
    pub samples: u64,
    pub failures: u64,
}

pub struct Totals {
    pub samples: u64,
    pub failures: u64,
    pub average: Millis,
    pub p90: Millis,
    pub p95: Millis,
    pub p99: Millis,
}

pub struct ScenarioRow { pub of: SampleOf, pub kind: SampleKind, pub totals: Totals, pub broke: Vec<Limit> }

/// What the analysis of a run stores in S3 and the page shows.
pub struct AnalysisResult {
    pub grouped_by: GroupedBy,
    pub source: PhaseSource,
    pub phases: Vec<MeasuredPhase>,
    pub edges: Edges,
    pub guess: Vec<Phase>, // the phases without what a person moved
    pub left_out: Vec<TimeWindow>, // whole buckets of 10 s that don't count, never in the ramp-up
    pub figures: Vec<Figures>, // of the whole run
    pub main: Option<MainAction>,
    pub judged: Option<Judged>, // `None` until a person confirmed the limits
    pub elements: Vec<NamedElement>, // what has figures or limits, in the order of the script
    pub scenarios: Vec<Scenario>, // the whole run, then each main thread group
}

/// A time in which nearly everything failed.
pub struct Outage { pub window: TimeWindow }

pub enum Cause { Request(ElementId), Outage(TimeWindow) }

/// Failures that go back to an earlier one in their thread, or to an outage.
pub struct Attributed {
    pub cause: Cause,
    pub cause_at: Timestamp, // the 10 s in which it failed
    pub element: ElementId,  // a request or a user action
    pub at: Timestamp,       // the 10 s in which these failures start
    pub failures: u64,
    pub is_guess: bool, // too few cases to confirm that one needs the other
}

pub struct Cascades {
    pub outages: Vec<Outage>,
    pub attributed: Vec<Attributed>,
    pub skipped: Vec<Skipped>, // what never ran because of a failure
}

pub enum Limit { Average(Millis), Percentile(Percentile, Millis), ErrorRate(Ratio) }

/// What isn't there isn't checked.
pub struct Limits {
    pub average: Option<Millis>,
    pub percentiles: BTreeMap<Percentile, Millis>,
    pub error_rate: Option<Ratio>,
}

pub struct Slas {
    pub default: Limits,
    pub overrides: BTreeMap<String, Limits>, // by name
}

pub enum Outcome { Kept, Broken, TooFew }

pub struct LimitCheck { pub samples: u64, pub measured: Amount, pub outcome: Outcome }

pub struct SlaVerdict {
    pub element: ElementId,
    pub limit: Limit,
    pub run: LimitCheck,
    pub phases: Vec<Option<LimitCheck>>, // `None` without samples in it
}

pub struct SlaVerdicts {
    pub verdicts: Vec<SlaVerdict>,
    pub without_samples: Vec<ElementId>,
    pub unknown: Vec<String>, // overrides whose name nothing has that runs
}

pub enum Measure { Errors, Limit(Limit), Percentile(Percentile), Throughput }
pub enum Signal { Errors, Sla, Latency, Throughput } // the worst first

/// A time in which one number of one element is out of line.
pub struct Sign {
    pub of: SampleOf,
    pub measure: Measure,
    pub window: TimeWindow,
    pub normal: Amount, // or the limit
    pub worst: Amount,
    pub whole_level: bool, // the worst of a limit is that of a level, not of a minute
}

pub enum Course { Spike, Burst, Shift }
pub enum Breaks { Run, Window, Nothing }

/// Most failures of a request took as long as each other.
pub struct Timeout { pub of: SampleOf, pub after: Millis }

pub struct Incident {
    pub signal: Signal,
    pub course: Course,
    pub breaks: Breaks,
    pub window: TimeWindow,
    pub ramp: Option<Ramp>, // when it begins while users are added
    pub phases: Vec<usize>,
    pub signs: Vec<Sign>,
    pub timeouts: Vec<Timeout>, // for the requests in its signs
    pub codes: Vec<FailureCode>, // of what failed first, then of what failed later
    pub consequences: BTreeMap<ElementId, u64>, // failures that go back to it
    pub samples: u64, // affected
}

pub enum Ramp { WarmUp, Break { users: u64, recovers: bool } }
pub enum NoteKind { WarmUp, RisesWithUsers, SlowerStep }

/// Slowness that is no incident.
pub struct Note {
    pub kind: NoteKind,
    pub window: TimeWindow,
    pub users: u64, // when it began, 0 when nobody knows
    pub signs: Vec<Sign>,
}

pub struct Detected {
    pub incidents: Vec<Incident>, // the most important first
    pub notes: Vec<Note>,
}

/// One number of one element in a phase that is clearly better or worse.
pub struct Difference {
    pub of: SampleOf,
    pub kind: SampleKind,
    pub measure: Measure,
    pub phase: usize,
    pub before: Amount, // what the baseline has
    pub now: Amount,
    pub is_better: bool,
}

/// A run against the baseline. In its signs, normal is what the baseline has.
pub struct AgainstBaseline {
    pub users: u64,
    pub baseline_users: u64,
    pub compared: usize, // requests and user actions with enough samples in both runs
    pub elements: usize, // of how many
    pub phases: Vec<usize>, // those in which any has enough
    pub differences: Vec<Difference>, // phase by phase
    pub incidents: Vec<Incident>, // one for each phase that is worse
}

/// The same for the page.
pub struct Compared {
    pub baseline: RunId,
    pub same_scripts: bool,
    pub same_load: bool, // otherwise the comparison is only for information
    pub comparison: AgainstBaseline,
}
```
